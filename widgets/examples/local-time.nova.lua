-- Часы с переключаемым форматом.
return {
    api = 1, id = "local-time", title = "Местное время", icon = "clock",
    width = 256, height = 188,
    render = function(ctx)
        return {
            ui.clock(ctx.state.seconds ~= 0),
            ui.text(ctx.date),
            ui.toggle("Секунды", "seconds", true)
        }
    end
}
