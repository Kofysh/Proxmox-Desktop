use super::*;

fn degrees(value:&Value)->Option<i64> {
    let parse=|v:&Value| v.as_i64().or_else(||v.as_str()?.split_whitespace().next()?.parse().ok()).filter(|v|(-40..=150).contains(v));
    if let Some(t)=parse(&value["temperature"]["current"]).or_else(||parse(&value["temperature"])) {return Some(t);}
    for a in value["attributes"].as_array().into_iter().flatten() {
        let name=a["name"].as_str().unwrap_or("").to_ascii_lowercase();
        if (a["id"]==194 || name.contains("temperature")) && let Some(n)=parse(&a["raw"]).or_else(||parse(&a["raw"]["value"])) {
            return Some(n);
        }
    }
    for line in value["text"].as_str().unwrap_or("").lines() {
        if let Some((key,value))=line.split_once(':') && key.trim().eq_ignore_ascii_case("temperature")
            && let Some(t)=parse(&Value::String(value.trim().into())) {return Some(t);}
    }
    None
}

pub(super) fn status(ui:&mut egui::Ui,v:&Value) {
    ui.horizontal_wrapped(|ui|{
        if let Some(health)=v["health"].as_str(){
            ui.strong(format!("SMART · {health}"));
        }
        if let Some(t)=degrees(v) {
            let color=if t>=60 {egui::Color32::LIGHT_RED} else {ui.visuals().text_color()};
            ui.colored_label(color,format!("{t} °C"));
        }
    });
}

#[test]
fn smart_reads_measured_temperatures_without_using_normalized_scores(){
    assert_eq!(degrees(&json!({"attributes":[{"id":194,"value":100,"raw":"42 (Min/Max 19/55)"}]})),Some(42));
    assert_eq!(degrees(&json!({"text":"Temperature: 39 Celsius"})),Some(39));
    assert_eq!(degrees(&json!({"attributes":[{"id":194,"value":120}]})),None);
}
