-- Для своего мода измени id и title. Число раундов задаётся здесь.
local goal = 3

---@param ctx NovaContext
---@param key NovaKey
---@param value integer
local function advance(ctx, key, value)
    if key ~= "advance" or value ~= 1 then return end
    local rounds = ctx.state.rounds or 0
    ctx.state.rounds = rounds >= goal and 0 or rounds + 1
end

---@type NovaMod
local mod = {
    api = 1, id = "my-mod", title = "Серия раундов", icon = "game",
    width = 224, height = 136,

    render = function(ctx)
        local rounds = ctx.state.rounds or 0
        return {
            ui.text("Сыграно  " .. rounds .. " из " .. goal),
            ui.button(rounds >= goal and "Начать заново" or "Зачесть раунд", "advance")
        }
    end,

    on_event = advance,
    test = function(ctx)
        advance(ctx, "advance", 1)
        assert(ctx.state.rounds == 1, "Первый раунд не засчитан")
        advance(ctx, "other", 1)
        assert(ctx.state.rounds == 1, "Неизвестная кнопка изменила счёт")
        ctx.state.rounds = goal
        advance(ctx, "advance", 1)
        assert(ctx.state.rounds == 0, "Серия не началась заново")
    end
}

return mod
