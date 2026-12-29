-- Таймер тренировки работает, пока виджет отображается.
local function advance(ctx)
    local s = ctx.state
    if s.running == 1 then
        s.elapsed = (s.elapsed or 0) + 1
        if s.elapsed >= 60 then
            s.rounds = math.min(999999, (s.rounds or 0) + 1)
            s.elapsed = 0
        end
    end
end

return {
    api = 1, id = "practice", title = "Тренировка", icon = "star",
    width = 280, height = 240,
    on_tick = advance,
    render = function(ctx)
        local left = 60 - (ctx.state.elapsed or 0)
        return {
            ui.toggle("Таймер", "running"),
            ui.text("До конца раунда  ·  " .. left .. " с"),
            ui.counter("Раунды", "rounds"),
            ui.slider("Сложность", "difficulty", 40)
        }
    end,
    test = function(ctx)
        ctx.state.running, ctx.state.elapsed = 1, 59
        advance(ctx)
        assert(ctx.state.rounds == 1 and ctx.state.elapsed == 0)
    end
}
