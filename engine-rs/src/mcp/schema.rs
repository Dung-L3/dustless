use super::descriptions;
use crate::ojson::{J, obj, text};

pub struct ToolDef {
    pub name: &'static str,
    pub description: &'static str,
    pub schema: J,
}

fn prop(kind: &str, description: &str, extra: Vec<(&str, J)>) -> J {
    let mut pairs: Vec<(String, J)> =
        vec![("type".to_string(), text(kind)), ("description".to_string(), text(description)), ("default".to_string(), J::Null)];
    for (key, value) in extra {
        match pairs.iter_mut().find(|(existing, _)| existing == key) {
            Some(slot) => slot.1 = value,
            None => pairs.push((key.to_string(), value)),
        }
    }
    J::Obj(pairs)
}

fn shape(properties: Vec<(&str, J)>, required: &[&str]) -> J {
    obj(vec![
        ("type", text("object")),
        ("properties", obj(properties)),
        ("required", J::Arr(required.iter().map(|name| text(name)).collect())),
        ("additionalProperties", J::Bool(false)),
    ])
}

fn tiers() -> J {
    J::Arr(vec![text("green"), text("yellow")])
}

pub fn definitions() -> Vec<ToolDef> {
    vec![
        ToolDef {
            name: "scan",
            description: descriptions::SCAN,
            schema: shape(
                vec![
                    ("rule_id", prop("string", "Only report this single rule id. Omit for every rule.", vec![])),
                    (
                        "min_bytes",
                        prop("number", "Ignore findings smaller than this many bytes.", vec![("minimum", J::Int(0)), ("default", J::Int(0))]),
                    ),
                    (
                        "roots",
                        prop(
                            "array",
                            "Restrict the scan to paths under these directories.",
                            vec![("items", obj(vec![("type", text("string"))])), ("default", J::Arr(vec![]))],
                        ),
                    ),
                ],
                &[],
            ),
        },
        ToolDef {
            name: "apply",
            description: descriptions::APPLY,
            schema: shape(
                vec![
                    (
                        "rule_ids",
                        prop(
                            "array",
                            "Exact rule ids to delete, as returned by scan. Anything not listed here is never touched.",
                            vec![("items", obj(vec![("type", text("string"))])), ("minItems", J::Int(1))],
                        ),
                    ),
                    (
                        "tier",
                        prop(
                            "string",
                            "Highest tier you may delete. 'green' deletes only regenerable caches. 'yellow' also deletes items that may still be in use, and needs the user's explicit approval.",
                            vec![("enum", tiers()), ("default", text("green"))],
                        ),
                    ),
                    (
                        "confirm",
                        prop(
                            "boolean",
                            "Must be true to delete anything. False (the default) makes this a dry run that returns the plan and deletes nothing.",
                            vec![("default", J::Bool(false))],
                        ),
                    ),
                    (
                        "allow_large",
                        prop(
                            "boolean",
                            "Raise the hard 50 GB per-call cap, only after the user approved the total size in bytes. Does NOT bypass confirm or the red-path guard.",
                            vec![("default", J::Bool(false))],
                        ),
                    ),
                ],
                &["rule_ids"],
            ),
        },
        ToolDef {
            name: "list_rules",
            description: descriptions::LIST_RULES,
            schema: shape(
                vec![("tier", prop("string", "Only list rules at this tier. Omit to list every rule.", vec![("enum", tiers())]))],
                &[],
            ),
        },
        ToolDef {
            name: "free_space",
            description: descriptions::FREE_SPACE,
            schema: shape(
                vec![("path", prop("string", "Directory whose filesystem should be measured. Defaults to the home directory.", vec![]))],
                &[],
            ),
        },
        ToolDef { name: "doctor", description: descriptions::DOCTOR, schema: shape(vec![], &[]) },
    ]
}
