-- Действия плеера требуют клика пользователя.
return {
    api = 1, id = "now-playing", title = "В эфире", icon = "music",
    width = 288, height = 224,
    render = function(ctx)
        return {
            ui.text("{track} · {artist}"),
            ui.progress("Сигнал", "peak"),
            ui.action(ctx.playing and "Пауза" or "Продолжить", "play_pause"),
            ui.action("Следующий трек", "next")
        }
    end
}
