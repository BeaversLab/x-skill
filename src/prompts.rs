use std::io::IsTerminal;

pub struct SelectItem<T: Clone> {
    pub label: String,
    pub hint: String,
    pub value: T,
}

pub fn is_interactive() -> bool {
    std::io::stdin().is_terminal() && std::env::var("CI").is_err()
}

/// Interactive multiselect using cliclack.
/// In non-interactive / CI environments, returns all item values.
pub fn multiselect<T: Clone + Eq + 'static>(
    prompt: &str,
    items: &[SelectItem<T>],
    preselected: &[T],
) -> anyhow::Result<Vec<T>> {
    if items.is_empty() {
        return Ok(Vec::new());
    }

    if !is_interactive() {
        if !preselected.is_empty() {
            return Ok(preselected.to_vec());
        }
        return Ok(items.iter().map(|i| i.value.clone()).collect());
    }

    let mut ms = cliclack::multiselect(prompt);
    for item in items {
        ms = ms.item(item.value.clone(), &item.label, &item.hint);
    }
    if !preselected.is_empty() {
        ms = ms.initial_values(preselected.to_vec());
    }
    ms = ms.required(false);

    let selected: Vec<T> = ms.interact()?;
    Ok(selected)
}
