-- Название кнопки зависит от текущей нагрузки.
return {
    api = 1, id = "performance", title = "Нагрузка", icon = "system",
    width = 288, height = 224,
    render = function(ctx)
        local hot = math.max(ctx.cpu, ctx.gpu) >= 90
        return {
            ui.metric("Процессор", "cpu"),
            ui.metric("Видеокарта", "gpu"),
            ui.progress("Память", "ram"),
            ui.action(hot and "Высокая нагрузка · Игры" or "Игровые профили", "open_games")
        }
    end
}
