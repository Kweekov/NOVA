-- Счёт двух команд. Счётчики передают новое значение в on_event.
local function score(ctx)
    local us = ctx.state.us or 0
    local them = ctx.state.them or 0
    if us == them then return "Ничья" end
    if us > them then return "Ведём  +" .. (us - them) end
    return "Отстаём на " .. (them - us)
end

local function change(ctx, key, value)
    if key == "reset" then
        ctx.state.us, ctx.state.them = 0, 0
    elseif key == "us" or key == "them" then
        ctx.state[key] = math.max(0, value)
    end
end

return {
    api = 1, id = "match", title = "Счёт матча", icon = "game",
    width = 288, height = 248,
    render = function(ctx)
        return {
            ui.counter("Мы", "us"),
            ui.counter("Соперник", "them"),
            ui.text(score(ctx)),
            ui.button("Новый матч", "reset")
        }
    end,
    on_event = change,
    test = function(ctx)
        assert(score(ctx) == "Ничья")
        change(ctx, "us", 3)
        change(ctx, "them", -1)
        assert(ctx.state.them == 0 and score(ctx) == "Ведём  +3")
        change(ctx, "reset", 1)
        assert(score(ctx) == "Ничья")
    end
}
