//! Prüft bereits lokal vorhandenes Provider-HTML, ohne Netzwerk/Spielzugriff.
use lol_companion::augment_tiers::parse_champion_tiers;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 2 {
        return Err("Aufruf: augment_tier_probe <mayhem|arena> <HTML-Datei>".into());
    }
    let mode = args[0].to_str().ok_or("Ungültiger Modus")?;
    let html = std::fs::read_to_string(&args[1])?;
    let entries = parse_champion_tiers(&html, mode)?;
    if entries.is_empty() {
        return Err("Keine Champion-Tiers erkannt".into());
    }
    println!(
        "{}",
        serde_json::json!({"mode":mode,"count":entries.len(),"first":entries.first(),"last":entries.last(),"noStatistics":entries.iter().all(|e|e.get("winRate").is_none()&&e.get("pickRate").is_none())})
    );
    Ok(())
}
