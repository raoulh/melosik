//! LMS sends the same field as a number or a string depending on the code path (`"9000"` after a
//! scan, `9000` before): every reader accepts both.

use serde_json::Value;

pub fn as_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

pub fn as_u32(v: &Value) -> Option<u32> {
    as_f64(v)
        .filter(|f| f.is_finite() && *f >= 0.0 && *f <= f64::from(u32::MAX))
        .map(|f| f as u32)
}

pub fn as_bool(v: &Value) -> Option<bool> {
    match v {
        Value::Bool(b) => Some(*b),
        _ => as_f64(v).map(|f| f != 0.0),
    }
}

/// Text form of a scalar, as LMS expects it in a command.
pub fn as_text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(u8::from(*b).to_string()),
        _ => None,
    }
}

pub fn field_u32(obj: &Value, key: &str) -> Option<u32> {
    obj.get(key).and_then(as_u32)
}

pub fn field_str(obj: &Value, key: &str) -> Option<String> {
    obj.get(key).and_then(as_text).filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn numbers_are_read_from_numbers_or_strings() {
        assert_eq!(as_u32(&json!(9000)), Some(9000));
        assert_eq!(as_u32(&json!("9000")), Some(9000));
        assert_eq!(as_u32(&json!(" 12.7 ")), Some(12));
        assert_eq!(as_u32(&json!(-1)), None);
        assert_eq!(as_u32(&json!("abc")), None);
        assert_eq!(as_u32(&json!(null)), None);
        assert_eq!(as_bool(&json!("1")), Some(true));
        assert_eq!(as_bool(&json!(0)), Some(false));
        assert_eq!(as_bool(&json!(true)), Some(true));
        assert_eq!(as_bool(&json!([])), None);
    }

    #[test]
    fn scalars_become_command_text() {
        assert_eq!(as_text(&json!("a")), Some("a".into()));
        assert_eq!(as_text(&json!(7)), Some("7".into()));
        assert_eq!(as_text(&json!(false)), Some("0".into()));
        assert_eq!(as_text(&json!({})), None);
        assert_eq!(field_str(&json!({"k": ""}), "k"), None);
        assert_eq!(field_str(&json!({"k": 3}), "k"), Some("3".into()));
        assert_eq!(field_u32(&json!({"k": "3"}), "k"), Some(3));
    }
}
