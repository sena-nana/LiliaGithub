//! 从 workflow 定义读出手动运行时要填的参数(纯函数)。

use serde_yaml_ng::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dispatch {
    pub name: String,
    pub inputs: Vec<Input>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input {
    pub key: String,
    /// 说明文字,没有写时是参数名。
    pub label: String,
    pub required: bool,
    pub kind: Kind,
    pub initial: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Text,
    Number,
    Flag,
    Choice(Vec<String>),
}

impl Input {
    /// 填的内容能不能提交。
    pub fn accepts(&self, value: &str) -> bool {
        let value = value.trim();
        if value.is_empty() {
            return !self.required;
        }
        match &self.kind {
            Kind::Number => value.parse::<f64>().is_ok_and(f64::is_finite),
            Kind::Choice(options) => options.iter().any(|option| option == value),
            Kind::Flag => matches!(value, "true" | "false"),
            Kind::Text => true,
        }
    }
}

/// 不能手动运行、或者定义读不出来时返回空。
pub fn dispatch(definition: &str, path: &str) -> Option<Dispatch> {
    let workflow = serde_yaml_ng::from_str::<Value>(definition).ok()?;
    let trigger = "workflow_dispatch";
    let inputs = match workflow.get("on")? {
        Value::String(event) => (event == trigger).then_some(None)?,
        Value::Sequence(events) => events
            .iter()
            .any(|event| event.as_str() == Some(trigger))
            .then_some(None)?,
        events => events.get(trigger)?.get("inputs"),
    };
    Some(Dispatch {
        name: workflow
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_else(|| path.rsplit('/').next().unwrap_or(path))
            .to_owned(),
        inputs: inputs
            .and_then(Value::as_mapping)
            .into_iter()
            .flatten()
            .filter_map(|(key, definition)| input(scalar(key)?, definition))
            .collect(),
    })
}

fn input(key: String, definition: &Value) -> Option<Input> {
    let default = definition.get("default").and_then(scalar);
    let kind = match definition.get("type").and_then(Value::as_str) {
        Some("boolean") => Kind::Flag,
        Some("number") => Kind::Number,
        Some("choice") => match definition.get("options").and_then(Value::as_sequence) {
            Some(options) if !options.is_empty() => {
                Kind::Choice(options.iter().filter_map(scalar).collect())
            }
            _ => Kind::Text,
        },
        _ => Kind::Text,
    };
    let initial = match &kind {
        Kind::Text | Kind::Number => default.unwrap_or_default(),
        Kind::Flag => default.unwrap_or_else(|| "false".to_owned()),
        // 与 GitHub 网页一致:没有默认值时是第一项。
        Kind::Choice(options) => default.or_else(|| options.first().cloned())?,
    };
    Some(Input {
        label: definition
            .get("description")
            .and_then(scalar)
            .filter(|text| !text.trim().is_empty())
            .unwrap_or_else(|| key.clone()),
        required: definition.get("required").and_then(Value::as_bool) == Some(true),
        key,
        kind,
        initial,
    })
}

fn scalar(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Bool(value) => Some(value.to_string()),
        Value::Number(value) => Some(value.to_string()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_of_declaring_the_trigger_is_understood() {
        let runnable = |definition: &str| dispatch(definition, ".github/workflows/a.yml");
        for definition in [
            "on: workflow_dispatch",
            "on: [push, workflow_dispatch]",
            "on: { push: , workflow_dispatch: }",
            "'on': { workflow_dispatch: { inputs: } }",
        ] {
            let found = runnable(definition).expect(definition);
            assert_eq!((found.name.as_str(), found.inputs.len()), ("a.yml", 0));
        }
        for definition in ["on: push", "on: [push]", "on: { push: }", "name: x", "["] {
            assert_eq!(runnable(definition), None, "{definition}");
        }
    }

    #[test]
    fn inputs_keep_their_order_kind_and_starting_value() {
        let found = dispatch(
            "
name: 发布
on:
  workflow_dispatch:
    inputs:
      version: { description: 版本号, required: true }
      retries: { type: number, default: 3 }
      channel: { type: choice, options: [stable, beta] }
      ring: { type: choice, options: [1, 2], default: 2 }
      dry_run: { type: boolean, default: true }
",
            "",
        )
        .unwrap();
        assert_eq!(found.name, "发布");
        let shown: Vec<_> = found
            .inputs
            .iter()
            .map(|input| (input.label.as_str(), input.required, input.initial.as_str()))
            .collect();
        assert_eq!(
            shown,
            [
                ("版本号", true, ""),
                ("retries", false, "3"),
                ("channel", false, "stable"),
                ("ring", false, "2"),
                ("dry_run", false, "true"),
            ]
        );
        assert_eq!(found.inputs[4].kind, Kind::Flag);
    }

    #[test]
    fn a_value_must_fit_the_declared_kind() {
        let found = dispatch(
            "on: { workflow_dispatch: { inputs: { n: { type: number }, s: { required: true }, c: { type: choice, options: [a] }, broken: { type: choice } } } }",
            "",
        )
        .unwrap();
        let accepts = |index: usize, value: &str| found.inputs[index].accepts(value);
        assert!(accepts(0, "") && accepts(0, "-1.5") && !accepts(0, "一"));
        assert!(accepts(1, "x") && !accepts(1, " "));
        assert!(accepts(2, "a") && !accepts(2, "b"));
        // 没有写选项时仍然可以填。
        assert_eq!(found.inputs[3].kind, Kind::Text);
    }
}
