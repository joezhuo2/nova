use serde::de::{DeserializeSeed, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};
use std::fmt;

const UNREAD: &[u8] = b"{\"type\":\"api-request";
const ATTACHMENT: &[u8] = b"\"attachment\":{\"type\":\"";
const HEAD: usize = 400;

#[derive(Clone, Copy)]
struct Slim {
    pictures: bool,
}

impl<'de> DeserializeSeed<'de> for Slim {
    type Value = Value;

    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Value, D::Error> {
        d.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Slim {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("any JSON value")
    }

    fn visit_bool<E>(self, v: bool) -> Result<Value, E> {
        Ok(v.into())
    }

    fn visit_i64<E>(self, v: i64) -> Result<Value, E> {
        Ok(v.into())
    }

    fn visit_u64<E>(self, v: u64) -> Result<Value, E> {
        Ok(v.into())
    }

    fn visit_f64<E>(self, v: f64) -> Result<Value, E> {
        Ok(v.into())
    }

    fn visit_str<E>(self, v: &str) -> Result<Value, E> {
        Ok(v.into())
    }

    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        let mut list = Vec::new();
        while let Some(v) = seq.next_element_seed(self)? {
            list.push(v);
        }
        Ok(list.into())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        let mut out = Map::new();
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "base64" | "originalFile" | "signature" | "rendered" | "wireToolInputs" | "serverClassifierContext" => _ = map.next_value::<IgnoredAny>()?,
                "data" if !self.pictures => _ = map.next_value::<IgnoredAny>()?,
                _ => _ = out.insert(key, map.next_value_seed(self)?),
            }
        }
        Ok(Value::Object(out))
    }
}

fn find(text: &[u8], what: &[u8]) -> Option<usize> {
    text.windows(what.len()).position(|w| w == what)
}

fn unread(line: &[u8]) -> bool {
    let head = &line[..line.len().min(HEAD)];
    let other = |i: usize| !line[i + ATTACHMENT.len()..].starts_with(b"queued_command\"") && find(&head[..i], b"\"message\":").is_none();
    line.starts_with(UNREAD) || find(head, ATTACHMENT).is_some_and(other)
}

pub fn read(line: &[u8], pictures: bool) -> Option<Value> {
    if unread(line) {
        return None;
    }
    let mut d = serde_json::Deserializer::from_slice(line);
    let v = Slim { pictures }.deserialize(&mut d).ok()?;
    d.end().ok().map(|()| v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_line_keeps_everything_but_what_nova_never_reads() {
        let line = json!({"type": "user", "n": [1, -2, 2.5, true, null, "é\n"], "message": {"content": [{"type": "image", "source": {"data": "iVBO", "media_type": "image/png"}}]}});
        let text = line.to_string() + "\n";
        assert_eq!(read(text.as_bytes(), true), Some(line.clone()));
        let mut bare = line.clone();
        bare["message"]["content"][0]["source"].as_object_mut().unwrap().remove("data");
        assert_eq!(read(text.as_bytes(), false), Some(bare));
        assert_eq!(read(br#"{"toolUseResult": {"file": {"base64": "aGk=", "type": "png"}, "originalFile": "old"}}"#, true), Some(json!({"toolUseResult": {"file": {"type": "png"}}})));
        assert_eq!(read(br#"{"type":"api-request-blob","message":{}}"#, true), None);
        assert_eq!(read(br#"{"parentUuid":"p","attachment":{"type":"hook_success","stdout":"x"},"type":"attachment"}"#, true), None);
        for kept in [r#"{"parentUuid":"p","attachment":{"type":"queued_command","prompt":"x"},"type":"attachment"}"#, r#"{"type":"user","message":{"content":[{"attachment":{"type":"file"}}]}}"#] {
            assert_eq!(read(kept.as_bytes(), true), Some(serde_json::from_str(kept).unwrap()));
        }
        assert!(read(b"{\"type\": \"user\"", true).is_none() && read(b"{} x", true).is_none(), "half a line or two are no line");
    }

    #[test]
    fn a_transcript_reads_the_same_with_or_without_the_parts_left_out() {
        for text in [include_str!("fixtures/transcript.jsonl"), include_str!("fixtures/subagent.jsonl")] {
            for line in text.lines() {
                let whole: Value = serde_json::from_str(line).unwrap();
                assert_eq!(super::super::parse::parse(&read(line.as_bytes(), true).unwrap(), "a"), super::super::parse::parse(&whole, "a"));
            }
        }
    }
}
