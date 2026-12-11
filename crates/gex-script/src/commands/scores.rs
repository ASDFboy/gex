//! Engine commands: achievements and scores. Achievements and score boards, kept on the player's computer and sent to Steam, Newgrounds and Game Jolt (Project settings → Online). (Guide text: command_guide.rs.)

use super::*;

/// Runs `name` if it's one of this group's commands; None if it isn't.
pub(super) fn run(st: &mut WorldState, _it: &mut Interp, name: &'static str, a: &Vec<Value>) -> Option<R<Value>> {
    let mut mine = true;
    let r: R<Value> = (|| match name {
        "ACHIEVE" => {
            let n = text_arg(name, &a, 0)?;
            let new = online(st).achieve(&n).map_err(|e| jlb::value::fault(format!("ACHIEVE: {}", e)))?;
            if new {
                st.queue.push_back(Pending::Event { target: None, handler: "on_achievement".into(), args: vec![Value::Text(n.as_str().into())] });
            }
            Ok(Value::Bool(new))
        }
        "ACHIEVED" => {
            let n = text_arg(name, &a, 0)?;
            Ok(Value::Bool(online(st).achieved(&n)))
        }
        "ACHIEVEMENTS" => Ok(list_table(online(st).achievements().into_iter().map(|n| Value::Text(n.as_str().into())).collect())),
        "POST_SCORE" => {
            let board = text_arg(name, &a, 0)?;
            let v = num_arg(&a, 1, 0.0);
            let shown = match a.get(2) {
                Some(Value::Text(t)) => t.to_string(),
                _ => String::new(),
            };
            online(st).post_score(&board, v, &shown).map_err(|e| jlb::value::fault(format!("POST_SCORE: {}", e)))?;
            Ok(Value::Null)
        }
        "BEST_SCORE" => {
            let board = text_arg(name, &a, 0)?;
            Ok(online(st).best(&board).map(num).unwrap_or(Value::Null))
        }
        "ONLINE_LOGIN" => {
            let service = text_arg(name, &a, 0)?.to_ascii_lowercase();
            let (u, t) = (match a.get(1) { Some(Value::Text(t)) => t.to_string(), _ => String::new() }, match a.get(2) { Some(Value::Text(t)) => t.to_string(), _ => String::new() });
            online(st).login(&service, &u, &t).map_err(|e| jlb::value::fault(format!("ONLINE_LOGIN: {}", e)))?;
            Ok(Value::Null)
        }
        "ONLINE_USER" => {
            let service = text_arg(name, &a, 0)?.to_ascii_lowercase();
            Ok(online(st).user(&service).map(|u| Value::Text(u.as_str().into())).unwrap_or(Value::Null))
        }
        _ => {
            mine = false;
            Ok(Value::Null)
        }
    })();
    mine.then_some(r)
}
