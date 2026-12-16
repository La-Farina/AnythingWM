use std::{collections::BTreeMap, env, fs, path::PathBuf};
pub const DEFAULT: &str = include_str!("../config");
pub struct Config {
    pub modifier: u32,
    pub mode: String,
    pub layout: String,
    pub gap: i64,
    pub border: i64,
    pub background: u64,
    pub autostart: String,
    pub active: u64,
    pub canvas_outline: u64,
    pub inactive: u64,
    pub ratio: i64,
    pub step: i64,
    pub zoom_step: i64,
    pub terminal: String,
    pub launcher: String,
    pub region_launcher: String,
    pub bindings: BTreeMap<String, String>,
}
pub fn load() -> Result<Config, String> {
    let path = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".config"))
        .join("anythingwm/wayland.conf");
    let extra = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.to_string()),
    };
    parse(&extra)
}
pub(crate) fn parse(extra: &str) -> Result<Config, String> {
    let mut map = BTreeMap::new();
    let mut bindings = BTreeMap::new();
    for line in DEFAULT
        .lines()
        .chain(extra.lines())
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
    {
        let (k, v) = line.split_once('=').ok_or(line)?;
        let (k, v) = (k.trim(), v.trim());
        if let Some(key) = k.strip_prefix("bind ") {
            if v == "none" {
                bindings.remove(key);
            } else if DEFAULT
                .lines()
                .any(|s| s.starts_with("bind ") && s.split_once('=').unwrap().1.trim() == v)
                || v.starts_with("exec ")
            {
                bindings.insert(key.to_string(), v.to_string());
            } else {
                return Err(line.into());
            }
        } else if matches!(
            k,
            "modifier"
                | "mode"
                | "layout"
                | "gap"
                | "border"
                | "active"
                | "canvas_outline"
                | "inactive"
                | "ratio"
                | "step"
                | "zoom_step"
                | "terminal"
                | "launcher"
                | "region_launcher"
                | "background"
                | "autostart"
        ) {
            map.insert(k, v);
        } else {
            return Err(line.into());
        }
    }
    let num = |key: &str, min: i64, max: i64| {
        map[key]
            .parse::<i64>()
            .ok()
            .filter(|v| *v >= min && *v <= max)
            .ok_or_else(|| key.to_owned())
    };
    let color = |k: &str| {
        u64::from_str_radix(map[k].trim_start_matches('#'), 16)
            .ok()
            .filter(|v| *v <= 0xffffff)
            .ok_or_else(|| k.to_owned())
    };
    if !matches!(map["mode"], "dynamic" | "float" | "canva" | "mono")
        || !matches!(map["layout"], "dwm" | "niri" | "hypr")
    {
        return Err("invalid mode or layout".into());
    }
    Ok(Config {
        modifier: match map["modifier"] {
            "Super" => 64,
            "Alt" => 8,
            _ => return Err("invalid modifier".into()),
        },
        mode: map["mode"].into(),
        layout: map["layout"].into(),
        gap: num("gap", 0, 100)?,
        border: num("border", 0, 20)?,
        ratio: num("ratio", 20, 90)?,
        step: num("step", 1, 10000)?,
        zoom_step: num("zoom_step", 5, 100)?,
        background: color("background")?,
        autostart: map["autostart"].into(),
        active: color("active")?,
        canvas_outline: if map.contains_key("canvas_outline") {
            color("canvas_outline")?
        } else {
            color("active")?
        },
        inactive: color("inactive")?,
        terminal: map["terminal"].into(),
        launcher: map["launcher"].into(),
        region_launcher: map["region_launcher"].into(),
        bindings,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overrides() {
        let c = parse("gap=0\nbind q=none\nbind b=exec firefox").unwrap();
        assert_eq!(c.gap, 0);
        assert!(!c.bindings.contains_key("q"));
        assert_eq!(c.bindings["b"], "exec firefox")
    }
    #[test]
    fn invalid() {
        assert!(parse("ratio=200").is_err());
        assert!(parse("bind a=oops").is_err())
    }
}

#[test]
fn outline_override() {
    assert_eq!(parse("active = 445566").unwrap().canvas_outline, 0x445566);
    assert_eq!(
        parse("canvas_outline = #a040de").unwrap().canvas_outline,
        0xa040de
    );
    assert!(parse("canvas_outline = xyz").is_err());
}
