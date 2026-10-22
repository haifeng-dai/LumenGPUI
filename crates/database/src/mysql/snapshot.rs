//! 用户确认后的 MySQL 完整快照替换原语。
//!
//! 只负责参数校验、批量 SQL 和事务原子性；覆盖方向、确认和本地基线由 services 编排。

use anyhow::{Context, Result};
use mysql_async::{Params, TxOpts, Value as MySqlValue, prelude::*};
use std::time::Instant;

use super::MySqlManager;
use super::sync::{entity_spec, mysql_error_category, mysql_value, validate_fields};
use crate::SyncEntityType;

impl MySqlManager {
    /// Replace all Lumen records in one transaction after explicit user
    /// confirmation. Unrelated tables are left alone. Versions start at 1;
    /// every source row receives a change-log entry for subsequent sync.
    pub async fn replace_sync_snapshot(&self, records: &[crate::RemoteRecord]) -> Result<i64> {
        const BATCH_ROWS: usize = 100;
        const BATCH_BYTES: u64 = 1024 * 1024;
        // 为 SQL、协议头和参数类型信息留出余量。
        const PACKET_RESERVE: u64 = 4096;

        struct InsertRow {
            params: Vec<MySqlValue>,
            key: String,
            bytes: u64,
        }

        let started = Instant::now();
        let total = records.len();
        log::info!("[MySQL snapshot] phase=validate event=start total={total}");
        let mut tables = SyncEntityType::ALL.map(|entity| (entity, Vec::<InsertRow>::new()));
        // 在任何 DELETE 之前完成格式校验和参数转换，保留原快照用于本地确认。
        for (index, record) in records.iter().enumerate() {
            let entity = record.entity_type;
            let (_, _, columns) = entity_spec(entity);
            let value = if entity == SyncEntityType::Annotation {
                crate::sync_download::normalize_annotation_payload(&record.payload, index)?.1
            } else {
                record.payload.clone()
            };
            validate_fields(&value, columns).with_context(|| {
                format!("快照字段校验失败: table={} index={index}", entity.as_str())
            })?;
            let key = record.canonical_key().with_context(|| {
                format!("快照主键无效: table={} index={index}", entity.as_str())
            })?;
            let params: Vec<_> = columns
                .iter()
                .map(|column| {
                    if *column == "version" {
                        MySqlValue::Int(1)
                    } else {
                        mysql_value(value.get(*column))
                    }
                })
                .collect();
            let bytes = params.iter().map(|value| value.bin_len() + 3).sum::<u64>()
                + (columns.len() * 2 + key.len() + entity.as_str().len() + 32) as u64;
            let (_, rows) = tables
                .iter_mut()
                .find(|(table_entity, _)| *table_entity == entity)
                .context("快照包含不支持的实体类型")?;
            rows.push(InsertRow { params, key, bytes });
        }
        log::info!(
            "[MySQL snapshot] phase=connection event=start total={total} elapsed_ms={}",
            started.elapsed().as_millis()
        );
        let pool = self.get_pool().await.context("获取快照覆盖连接池失败")?;
        let mut conn = pool.get_conn().await.context("等待快照覆盖连接失败")?;
        let max_packet: u64 = conn
            .query_first("SELECT @@max_allowed_packet")
            .await
            .context("读取 MySQL 报文上限失败")?
            .context("MySQL 未返回报文上限")?;
        let packet_budget = max_packet
            .checked_sub(PACKET_RESERVE)
            .filter(|budget| *budget > 0)
            .context("MySQL 报文上限过小，无法执行快照覆盖")?;
        let batch_budget = BATCH_BYTES.min(packet_budget);
        for (entity, rows) in &tables {
            if let Some(row) = rows.iter().find(|row| row.bytes > packet_budget) {
                anyhow::bail!(
                    "单条快照记录超过 MySQL 报文上限: table={} bytes={} max_allowed_packet={max_packet}",
                    entity.as_str(),
                    row.bytes
                );
            }
        }
        log::info!(
            "[MySQL snapshot] phase=transaction event=start total={total} batch_rows={BATCH_ROWS} batch_bytes={batch_budget} elapsed_ms={}",
            started.elapsed().as_millis()
        );
        let mut tx = conn
            .start_transaction(TxOpts::default())
            .await
            .context("开启快照覆盖事务失败")?;
        let result: Result<i64> = async {
            for entity in SyncEntityType::ALL.iter().rev() {
                let table = entity.as_str();
                log::info!("[MySQL snapshot] phase=clear event=start table={table}");
                tx.query_drop(format!("DELETE FROM `{table}`"))
                    .await
                    .with_context(|| format!("清理快照目标表失败: table={table}"))?;
            }
            log::info!("[MySQL snapshot] phase=clear event=start table=sync_changes");
            tx.query_drop("DELETE FROM sync_changes")
                .await
                .context("清理快照变化日志失败")?;
            // 已写入当前事务的条数；只有最后 COMMIT 成功才算覆盖完成。
            let mut processed = 0;
            for (entity, rows) in &tables {
                let (table, _, columns) = entity_spec(*entity);
                let fields = columns
                    .iter()
                    .map(|column| format!("`{column}`"))
                    .collect::<Vec<_>>()
                    .join(",");
                let placeholders = format!("({})", vec!["?"; columns.len()].join(","));
                let mut start = 0;
                while start < rows.len() {
                    let mut end = start;
                    let mut bytes = 0;
                    while end < rows.len() && end - start < BATCH_ROWS {
                        // 大于软上限的单条记录单独发送；硬上限已在事务前校验。
                        if end > start && bytes + rows[end].bytes > batch_budget {
                            break;
                        }
                        bytes += rows[end].bytes;
                        end += 1;
                    }
                    let batch = &rows[start..end];
                    let batch_started = Instant::now();
                    log::info!(
                        "[MySQL snapshot] phase=write_rows event=start table={table} rows={} processed={processed} total={total} elapsed_ms={}",
                        batch.len(),
                        started.elapsed().as_millis()
                    );
                    let values = std::iter::repeat_n(placeholders.as_str(), batch.len())
                        .collect::<Vec<_>>()
                        .join(",");
                    let params = batch
                        .iter()
                        .flat_map(|row| row.params.iter().cloned())
                        .collect::<Vec<_>>();
                    tx.exec_drop(
                        format!("INSERT INTO `{table}` ({fields}) VALUES {values}"),
                        Params::Positional(params),
                    )
                    .await
                    .with_context(|| {
                        format!("批量写入快照失败: table={table} rows={start}..{end}")
                    })?;
                    log::info!(
                        "[MySQL snapshot] phase=write_changes event=start table={table} rows={}",
                        batch.len()
                    );
                    let values = std::iter::repeat_n("(?,?,1)", batch.len())
                        .collect::<Vec<_>>()
                        .join(",");
                    let params = batch
                        .iter()
                        .flat_map(|row| [
                            MySqlValue::Bytes(table.as_bytes().to_vec()),
                            MySqlValue::Bytes(row.key.as_bytes().to_vec()),
                        ])
                        .collect::<Vec<_>>();
                    tx.exec_drop(
                        format!("INSERT INTO sync_changes (entity_type,entity_id,version) VALUES {values}"),
                        Params::Positional(params),
                    )
                    .await
                    .with_context(|| {
                        format!("批量写入快照变化日志失败: table={table} rows={start}..{end}")
                    })?;
                    processed += batch.len();
                    log::info!(
                        "[MySQL snapshot] phase=batch event=complete table={table} processed={processed} total={total} batch_ms={} elapsed_ms={}",
                        batch_started.elapsed().as_millis(),
                        started.elapsed().as_millis()
                    );
                    start = end;
                }
            }
            log::info!("[MySQL snapshot] phase=sequence event=start");
            Ok(tx
                .query_first("SELECT COALESCE(MAX(sequence),0) FROM sync_changes")
                .await
                .context("读取快照变化日志游标失败")?
                .unwrap_or(0))
        }
        .await;
        let sequence = match result {
            Ok(sequence) => sequence,
            Err(error) => {
                log::warn!(
                    "[MySQL snapshot] phase=rollback event=start elapsed_ms={} error_category={}",
                    started.elapsed().as_millis(),
                    mysql_error_category(&error)
                );
                if let Err(rollback_error) = tx.rollback().await {
                    log::warn!(
                        "[MySQL snapshot] phase=rollback event=failed error_category={}",
                        mysql_error_category(&rollback_error.into())
                    );
                } else {
                    log::info!("[MySQL snapshot] phase=rollback event=complete");
                }
                return Err(error);
            }
        };
        log::info!(
            "[MySQL snapshot] phase=commit event=start elapsed_ms={}",
            started.elapsed().as_millis()
        );
        tx.commit().await.context("提交快照覆盖事务失败")?;
        log::info!(
            "[MySQL snapshot] phase=commit event=complete total={total} sequence={sequence} elapsed_ms={}",
            started.elapsed().as_millis()
        );
        Ok(sequence)
    }
}
