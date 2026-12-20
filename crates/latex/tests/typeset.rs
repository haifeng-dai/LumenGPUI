use latex::typeset::{MathError, MathMode, REFERENCE_FONT_SIZE, TypesetEngine};

#[test]
fn renders_core_math_constructs() {
    let mut engine = TypesetEngine::new().expect("engine init");
    let cases: &[(&str, MathMode)] = &[
        (r"\alpha + \beta = \gamma", MathMode::Inline),
        (r"x_i^2 + y_{i,j}^{n+1}", MathMode::Inline),
        (r"\frac{a}{b}", MathMode::Inline),
        (r"\frac{1}{1 + \frac{1}{x}}", MathMode::Display),
        (r"\sqrt{x^2 + y^2}", MathMode::Inline),
        (r"\sqrt[3]{x + 1}", MathMode::Display),
        (
            r"\sum_{i=1}^n x_i + \int_0^\infty e^{-t} dt + \lim_{x\to 0} \frac{\sin x}{x}",
            MathMode::Display,
        ),
        (r"\mathbb{R}^d, \mathbf{x}", MathMode::Inline),
        (
            r"\begin{pmatrix} a & b \\ c & d \end{pmatrix}",
            MathMode::Display,
        ),
        (
            r"\begin{bmatrix} 1 & 0 \\ 0 & 1 \end{bmatrix}",
            MathMode::Display,
        ),
        (
            r"f(x) = \begin{cases} x^2, & x \ge 0 \\ -x, & x < 0 \end{cases}",
            MathMode::Display,
        ),
        (
            r"\begin{aligned} a &= b + c \\ &= d \end{aligned}",
            MathMode::Display,
        ),
        (r"\text{loss}(x) + \mathrm{Re}(z)", MathMode::Inline),
        (r"\binom{n}{k}", MathMode::Inline),
        (r"x \stackrel{\text{def}}{=} y", MathMode::Inline),
    ];

    for &(latex, mode) in cases {
        let layout = engine
            .render(latex, mode)
            .unwrap_or_else(|err| panic!("failed to render `{latex}`: {err}"));
        assert!(layout.svg.contains("<svg"), "missing <svg for `{latex}`");
        assert!(layout.width > 0.0 && layout.height > 0.0);
        assert!(layout.baseline >= 0.0 && layout.baseline <= layout.height);
    }
}

#[test]
fn inline_baseline_and_metric_scaling() {
    let mut engine = TypesetEngine::new().expect("engine init");
    let layout = engine
        .render(r"x_i^2", MathMode::Inline)
        .expect("inline render");
    assert!(layout.baseline > 0.0 && layout.baseline < layout.height);

    let ref_m = layout.metrics(REFERENCE_FONT_SIZE);
    assert!((ref_m.width - layout.width).abs() < 1e-4);
    assert!((ref_m.height - layout.height).abs() < 1e-4);
    assert!((ref_m.baseline - layout.baseline).abs() < 1e-4);

    let scaled = layout.metrics(20.0);
    let ratio = 20.0 / REFERENCE_FONT_SIZE;
    assert!((scaled.width - layout.width * ratio).abs() < 1e-3);
    assert!((scaled.height - layout.height * ratio).abs() < 1e-3);
    assert!((scaled.baseline - layout.baseline * ratio).abs() < 1e-3);
}

#[test]
fn rejects_empty_oversized_and_unsafe_inputs_then_recovers() {
    let mut engine = TypesetEngine::new().expect("engine init");

    assert!(matches!(
        engine.render("   ", MathMode::Inline),
        Err(MathError::Empty)
    ));
    let huge = "x".repeat(5000);
    assert!(matches!(
        engine.render(&huge, MathMode::Display),
        Err(MathError::InputTooLarge)
    ));
    // External file read must never succeed
    assert!(
        engine
            .render(r#"\input{/etc/passwd}"#, MathMode::Display)
            .is_err()
    );

    // Engine must stay usable after errors
    let ok = engine.render(r"\frac{1}{2}", MathMode::Inline);
    assert!(ok.is_ok());
}

#[test]
fn chinese_text_fallback_renders_or_reports_missing_glyph() {
    let mut engine = TypesetEngine::new().expect("engine init");
    match engine.render(r"\text{速度}=v", MathMode::Inline) {
        Ok(layout) => {
            assert!(layout.svg.contains("<svg"));
            assert!(layout.width > 0.0 && layout.height > 0.0);
        }
        Err(MathError::MissingGlyph) => {
            // Acceptable on minimal CI environments without CJK system fonts.
        }
        Err(err) => panic!("unexpected error for CJK formula: {err}"),
    }
}
