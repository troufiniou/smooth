//! The lines between Smooth and the process an extension runs in: one JSON object in each.
use super::node::{Node, Tree};
use super::tame;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// A longer line ends the extension: nothing that fits on a screen needs one.
pub const LONGEST: usize = 1 << 20;

/// What the extension says.
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    /// This is how the view looks now, for the `rev`th time. `after` is the number of the data it was made from.
    View {
        view: String,
        tree: Tree,
        rev: u64,
        after: u64,
    },
    Hits {
        query: u64,
        hits: Vec<Hit>,
    },
    /// It wants something done, and waits for the answer with this number.
    Ask {
        id: u64,
        want: Want,
    },
    /// For the author.
    Log {
        level: Level,
        text: String,
    },
    /// The script made a mistake, or took too long.
    Failed {
        text: String,
    },
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Level {
    #[default]
    Info,
    Warn,
    Error,
}

/// A result of the search.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Hit {
    pub title: String,
    pub sub: String,
    pub icon: Option<super::node::Glyph>,
    /// Instead of an icon: an emoji or up to three letters.
    pub mark: String,
    /// What Enter does, in a word: `Copy`, `Play`. Without it, it says so itself.
    pub action: String,
    /// What happens when it is chosen.
    pub copy: Option<String>,
    pub open: Option<String>,
    pub click: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "do", rename_all = "kebab-case")]
pub enum Want {
    Fetch(Fetch),
    /// An address in the browser.
    Open {
        url: String,
    },
    Copy {
        text: String,
    },
    /// Keep this until the next start; without a value it is forgotten.
    Store {
        key: String,
        value: Option<Value>,
    },
    Registry {
        path: String,
        name: String,
    },
    /// `play-pause`, `next` or `previous`.
    Media {
        key: String,
    },
    Window {
        id: i64,
        act: WindowAct,
    },
    /// Close the panel.
    Close,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WindowAct {
    Focus,
    Close,
    Minimize,
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Fetch {
    pub url: String,
    pub method: String,
    pub headers: BTreeMap<String, String>,
    pub body: Option<String>,
}

#[derive(Deserialize)]
#[serde(tag = "say", rename_all = "kebab-case")]
enum Raw {
    View {
        view: String,
        root: Box<Node>,
        rev: u64,
        #[serde(default)]
        after: u64,
    },
    Hits {
        query: u64,
        hits: Vec<Hit>,
    },
    Ask {
        id: u64,
        want: Want,
    },
    Log {
        #[serde(default)]
        level: Level,
        text: String,
    },
    Failed {
        text: String,
    },
}

impl Said {
    pub fn parse(line: &str) -> Result<Said, String> {
        Ok(match serde_json::from_str(line).map_err(|e| e.to_string())? {
            Raw::View { view, root, rev, after } => Said::View { tree: Tree::new(*root)?, view, rev, after },
            Raw::Hits { query, hits } => {
                let tidy = |h: Hit| Hit {
                    title: tame(&h.title, 200).replace('\n', " "),
                    sub: tame(&h.sub, 200).replace('\n', " "),
                    mark: tame(&h.mark, 8),
                    action: tame(&h.action, 24).replace('\n', " "),
                    ..h
                };
                Said::Hits { query, hits: hits.into_iter().take(20).map(tidy).filter(|h| !h.title.is_empty()).collect() }
            }
            Raw::Ask { id, want } => Said::Ask { id, want },
            Raw::Log { level, text } => Said::Log { level, text: tame(&text, 2000) },
            Raw::Failed { text } => Said::Failed { text: tame(&text, 2000) },
        })
    }
}

/// What Smooth says.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "say", rename_all = "kebab-case")]
pub enum Tell {
    /// The first line: everything it needs to begin.
    Start {
        main: String,
        /// The scripts of the extension by name. The process cannot read a file.
        files: BTreeMap<String, String>,
        settings: BTreeMap<String, Value>,
        storage: BTreeMap<String, Value>,
        /// The language and the version of Smooth.
        locale: String,
        version: String,
        dark: bool,
    },
    /// Somebody has clicked on this, in the view as it was then. For a result of the search the view is `search`.
    Event {
        view: String,
        rev: u64,
        handler: u32,
        #[serde(skip_serializing_if = "Option::is_none")]
        value: Option<Value>,
    },
    /// Which of its views can be seen now.
    See {
        views: Vec<String>,
    },
    /// The newest of `windows`, `media`, `system`, `theme` or `settings`.
    Data {
        topic: String,
        number: u64,
        value: Value,
    },
    Answer {
        id: u64,
        ok: bool,
        value: Value,
    },
    Query {
        query: u64,
        text: String,
    },
}
impl Tell {
    pub fn line(&self) -> String {
        let mut s = serde_json::to_string(self).unwrap_or_default();
        s.push('\n');
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_it_says() {
        let s = Said::parse(r#"{"say":"view","view":"island:main","root":{"type":"text","text":"Hi"},"rev":1,"after":4}"#).unwrap();
        assert!(matches!(s, Said::View { after: 4, ref tree, .. } if tree.nodes[0].text == "Hi"));
        let s = Said::parse(r#"{"say":"ask","id":1,"want":{"do":"fetch","url":"https://a.de/"}}"#).unwrap();
        assert!(matches!(s, Said::Ask { id: 1, want: Want::Fetch(ref f) } if f.url == "https://a.de/" && f.method.is_empty()));
        assert_eq!(Said::parse(r#"{"say":"ask","id":1,"want":{"do":"close"}}"#).unwrap(), Said::Ask { id: 1, want: Want::Close });
        assert!(Said::parse(r#"{"say":"ask","id":1,"want":{"do":"format-disk"}}"#).is_err());
        assert!(Said::parse("nonsense").is_err());
    }
    #[test]
    fn hits_are_tidy() {
        let line = serde_json::json!({"say": "hits", "query": 2, "hits": vec![serde_json::json!({"title": "a\nb"}); 50]}).to_string();
        let Said::Hits { hits, .. } = Said::parse(&line).unwrap() else { panic!() };
        assert_eq!((hits.len(), hits[0].title.as_str()), (20, "a b"));
    }
    #[test]
    fn what_it_is_told_is_one_line() {
        let l = Tell::Event { view: "island:a".into(), rev: 2, handler: 3, value: Some("a\nb".into()) }.line();
        assert_eq!(l, "{\"say\":\"event\",\"view\":\"island:a\",\"rev\":2,\"handler\":3,\"value\":\"a\\nb\"}\n");
    }
    #[test]
    fn deep_nonsense_does_not_overflow() {
        let line = format!("{{\"say\":\"view\",\"view\":\"a\",\"root\":{}", "{\"type\":\"column\",\"children\":[".repeat(100_000));
        assert!(Said::parse(&line).is_err());
    }
}
