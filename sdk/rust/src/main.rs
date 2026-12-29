mod music;
mod protocol;
mod recap;
mod series;

fn main() -> std::io::Result<()> {
    protocol::run(|init| match init["kind"].as_str()? {
        "player" => Some(Box::new(music::Deck::new(false))),
        "shell" => Some(Box::new(music::Deck::new(true))),
        "service" => Some(Box::new(recap::Sessions::default())),
        "widget" => Some(Box::new(series::Series::load())),
        _ => None,
    })
}
