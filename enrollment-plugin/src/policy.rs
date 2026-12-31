use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub(super) enum Decision {
    Allow = 0,
    Full = 1,
    SameCourse = 2,
    Conflict = 3,
    Incomplete = 4,
    NotFound = 5,
}

type Slots = [[u32; 60]; 7];

pub(super) fn evaluate(input: &Value) -> Decision {
    let Some(section) = input["section"].as_str().filter(|id| super::valid_id(id)) else {
        return Decision::Incomplete;
    };
    let Some((code, _)) = section.rsplit_once('-') else {
        return Decision::Incomplete;
    };
    let selected = input["selected"].as_array();
    if selected.is_some_and(|rows| {
        rows.iter().any(|row| row["id"] == section || row["code"] == code)
    }) {
        return Decision::SameCourse;
    }

    let Some(row) = input.get("row") else {
        return Decision::Incomplete;
    };
    if row.is_null() {
        return Decision::NotFound;
    }
    let Some(remaining) = row["remaining"].as_str().map(|text| text.trim_matches(js_space)) else {
        return Decision::Incomplete;
    };
    if !remaining.is_empty() && remaining.bytes().all(|byte| byte == b'0') {
        return Decision::Full;
    }
    if remaining.is_empty() || remaining.len() > 6 ||
        !remaining.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Decision::Incomplete;
    }
    let Some(selected) = selected else {
        return Decision::Incomplete;
    };
    let Some(target) = row["schedule"].as_str().and_then(meeting_slots) else {
        return Decision::Incomplete;
    };

    let mut incomplete = false;
    for row in selected {
        let valid_id = row["id"].as_str().is_some_and(|id| !id.is_empty() && id.encode_utf16().count() <= 128);
        let valid_code = row["code"].as_str().is_some_and(|code| {
            !code.is_empty() && code == code.trim_matches(js_space) && code.encode_utf16().count() <= 128
        });
        if !valid_id || !valid_code {
            incomplete = true;
            continue;
        }
        let Some(occupied) = row["schedule"].as_str().and_then(meeting_slots) else {
            incomplete = true;
            continue;
        };
        if target.iter().flatten().zip(occupied.iter().flatten()).any(|(a, b)| a & b != 0) {
            return Decision::Conflict;
        }
    }
    if incomplete {
        Decision::Incomplete
    } else {
        Decision::Allow
    }
}

fn js_space(ch: char) -> bool {
    matches!(ch,
        '\u{0009}'..='\u{000D}' | ' ' | '\u{00A0}' | '\u{1680}' |
        '\u{2000}'..='\u{200A}' | '\u{2028}' | '\u{2029}' | '\u{202F}' |
        '\u{205F}' | '\u{3000}' | '\u{FEFF}'
    )
}

fn bounded_range(text: &str, maximum: u32) -> Option<u64> {
    let number = |part: &str| {
        if (1..=2).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_digit()) {
            part.parse::<u32>().ok()
        } else {
            None
        }
    };
    let mut mask = 0;
    for part in text.split([',', '，', '、']) {
        let (first, last) = part.split_once('-').unwrap_or((part, part));
        let (first, last) = (number(first)?, number(last)?);
        if first == 0 || last < first || last > maximum {
            return None;
        }
        for item in first..=last {
            mask |= 1_u64 << (item - 1);
        }
    }
    Some(mask)
}

fn meeting_slots(text: &str) -> Option<Slots> {
    let lines = text.trim_matches(js_space);
    let separator = |ch| matches!(ch, ';' | '；' | '\n');
    if lines.is_empty() || text.encode_utf16().count() > 4096 ||
        lines.starts_with(separator) || lines.ends_with(separator)
    {
        return None;
    }
    let mut slots = [[0; 60]; 7];
    for line in lines.split(separator).filter(|line| !line.is_empty()) {
        let line: String = line.chars().filter(|ch| !js_space(*ch)).collect();
        let content = line.strip_prefix("星期").or_else(|| line.strip_prefix('周'))?;
        let day = content.chars().next()?;
        let weekday = match day {
            '一' => 0,
            '二' => 1,
            '三' => 2,
            '四' => 3,
            '五' => 4,
            '六' => 5,
            '日' | '天' => 6,
            _ => return None,
        };
        let (periods, rest) = content[day.len_utf8()..].split_once("节{")?;
        let (weeks, parity) = rest.split_once("周}")?;
        let periods = bounded_range(periods, 24)? as u32;
        let weeks = bounded_range(weeks, 60)?;
        let weeks = if parity.is_empty() {
            weeks
        } else {
            match parity.strip_prefix(['(', '（'])?.strip_suffix([')', '）'])? {
                "全周" => weeks,
                "单周" => weeks & 0x5555_5555_5555_5555,
                "双周" => weeks & 0xAAAA_AAAA_AAAA_AAAA,
                _ => return None,
            }
        };
        if weeks == 0 {
            return None;
        }
        for (week, occupied) in slots[weekday].iter_mut().enumerate() {
            if weeks & (1_u64 << week) != 0 {
                *occupied |= periods;
            }
        }
    }
    Some(slots)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn request(schedule: &str) -> Value {
        json!({
            "section": "TB001WY24Ⅱ-02",
            "row": {"remaining": " 2 ", "schedule": schedule},
            "selected": [],
        })
    }

    #[test]
    fn honors_decision_order() {
        let mut input = request("周一1-2节{1-20周}");
        assert_eq!(evaluate(&input), Decision::Allow);
        input["selected"] = Value::Null;
        assert_eq!(evaluate(&input), Decision::Incomplete);
        input["row"]["remaining"] = json!("0000000");
        assert_eq!(evaluate(&input), Decision::Full);
        input["row"] = Value::Null;
        assert_eq!(evaluate(&input), Decision::NotFound);
        input["selected"] = json!([{"id":"TB001WY24Ⅱ-01","code":"TB001WY24Ⅱ","schedule":""}]);
        assert_eq!(evaluate(&input), Decision::SameCourse);
    }

    #[test]
    fn matches_week_parity_ranges_and_sunday_aliases() {
        let mut input = request("周天 1、3-4 节{1-60周}(双周)；\n周一23，24节{60周}");
        input["selected"] = json!([{"id":"other","code":"B","schedule":"星期日4节{1-59周}（单周）"}]);
        assert_eq!(evaluate(&input), Decision::Allow);
        input["selected"][0]["schedule"] = json!("星期日4节{60周}（双周）");
        assert_eq!(evaluate(&input), Decision::Conflict);
        input["selected"][0]["schedule"] = json!("周一24节{60周}");
        assert_eq!(evaluate(&input), Decision::Conflict);
    }

    #[test]
    fn prevents_permission_for_incomplete_schedules_and_rows() {
        for schedule in [
            "", "周一1节{2周}(单周)", "周一1节{1周};", ";周一1节{1周}",
            "周一０1节{1周}", "周一0节{1周}", "周一25节{1周}", "周一1节{61周}",
            "周一1节{2-1周}", "周一1节{1周}(第三周)", "周\u{0085}一1节{1周}",
        ] {
            assert_eq!(evaluate(&request(schedule)), Decision::Incomplete, "{schedule}");
        }
        let mut input = request("周一1节{1周}");
        input["selected"] = json!([
            {"id":"unknown","code":"B","schedule":""},
            {"id":"conflict","code":"C","schedule":"周一1节{1周}"},
        ]);
        assert_eq!(evaluate(&input), Decision::Conflict);
        input["selected"][1]["schedule"] = json!("周二1节{1周}");
        assert_eq!(evaluate(&input), Decision::Incomplete);
        input["selected"] = json!([{"schedule":"周二1节{1周}"}]);
        assert_eq!(evaluate(&input), Decision::Incomplete);
        input["selected"] = json!([]);
        input["section"] = json!("A");
        assert_eq!(evaluate(&input), Decision::Incomplete);
    }
}
