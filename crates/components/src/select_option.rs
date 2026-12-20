use gpui::SharedString;
use gpui_component::{
    IndexPath,
    select::{SearchableVec, SelectItem},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectOption {
    pub value: SharedString,
    pub title: SharedString,
}

impl SelectOption {
    pub fn new(value: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            title: title.into(),
        }
    }
}

impl SelectItem for SelectOption {
    type Value = SharedString;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn value(&self) -> &Self::Value {
        &self.value
    }
}

pub type SelectVec = SearchableVec<SelectOption>;

pub fn select_vec(items: Vec<(SharedString, SharedString)>) -> SelectVec {
    SearchableVec::new(
        items
            .into_iter()
            .map(|(value, title)| SelectOption::new(value, title))
            .collect::<Vec<_>>(),
    )
}

pub fn select_index(items: &[(SharedString, SharedString)], value: &str) -> Option<IndexPath> {
    items
        .iter()
        .position(|(option_value, _)| option_value.as_ref() == value)
        .map(IndexPath::new)
}
