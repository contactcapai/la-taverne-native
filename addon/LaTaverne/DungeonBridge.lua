-- Read-only interoperability with the user's installed DungeonJournal.
-- No third-party database or implementation is bundled with La Taverne.
local function text(v, max)
    local s = type(v) == "string" and v or ""
    s = s:gsub("|c%x%x%x%x%x%x%x%x", ""):gsub("|r", ""):gsub("[%c]", " ")
    -- Limit by UTF-8 codepoints; do not cut a multibyte character.
    local n, stop = 0, #s
    for i = 1, #s do
        local b = s:byte(i)
        if b < 128 or b >= 192 then
            n = n + 1
            if n > max then stop = i - 1; break end
        end
    end
    return s:sub(1, stop)
end
local function state(id)
    if C_QuestLog then
        if C_QuestLog.IsQuestFlaggedCompleted and C_QuestLog.IsQuestFlaggedCompleted(id) then return "done" end
        if C_QuestLog.IsOnQuest and C_QuestLog.IsOnQuest(id) then return "active" end
        if C_QuestLog.IsQuestFlaggedCompleted then return "todo" end
    end
    return "unknown"
end
local function integer(v, max)
    local n = tonumber(v)
    if not n or n ~= n or n < 0 or n > max or n ~= math.floor(n) then return nil end
    return n
end
function LaTaverneAPI.Dungeons(array)
    local out, fdj = array(), _G.ForeverDungeonJournal_NS
    LaTaverneAPI.journalState = "missing"
    if type(fdj) ~= "table" or type(fdj.DB) ~= "table" or type(fdj.ORDER) ~= "table" then return out end
    LaTaverneAPI.journalState = "ready"
    local total, totalSteps, budget = 0, 0, 0
    local states = {}
    local function progress(id)
        if not states[id] then states[id] = state(id) end
        return states[id]
    end
    local function partial() LaTaverneAPI.journalState = "partial" end
    local function accept(row, overhead)
        local size = overhead
        for _, value in pairs(row) do if type(value) == "string" then size = size + #value end end
        if budget + size > 450000 then partial(); return false end
        budget = budget + size
        return true
    end
    local function quest(q)
        local id = integer(q.id, 999999999)
        if not id or id <= 0 then return nil end
        local function field(key, limit)
            local value = q[key]
            if fdj.LocalizeQuestField then value = fdj.LocalizeQuestField(id, key, value) end
            return text(value, limit)
        end
        return {id=id, name=field("name", 100), pickup=field("pickup", 300),
            objective=field("objective", 300), note=field("note", 300),
            faction=text(q.faction, 30), classOnly=text(q.classOnly, 30),
            requires=integer(q.requires, 999) or 0, status=progress(id), steps=array()}
    end
    for _, key in ipairs(fdj.ORDER) do
        if #out >= 60 or total >= 700 then partial(); break end
        local d = fdj.DB[key]
        if type(d) == "table" then
            local name = fdj.LocalizeDungeonName and fdj.LocalizeDungeonName(key) or key
            local location = fdj.LocalizeDungeonField and fdj.LocalizeDungeonField(key, "location", d.location) or d.location
            local entry = {key=text(key, 100), name=text(name, 100), level=text(d.level, 30),
                location=text(location, 250), quests=array()}
            if not accept(entry, 100) then break end
            for _, q in ipairs(d.quests or {}) do
                if #entry.quests >= 80 or total >= 700 then partial(); break end
                local row = type(q) == "table" and quest(q)
                if row then
                    if not accept(row, 250) then break end
                    for _, step in ipairs((fdj.QUEST_PREREQ_CHAINS or {})[row.id] or {}) do
                        if #row.steps >= 30 or totalSteps >= 1200 then partial(); break end
                        local details = (fdj.QUEST_PREREQ_DETAILS or {})[step.id] or {}
                        local info = quest({id=step.id, name=step.name, pickup=details.pickup,
                            objective=details.objective, note=details.note})
                        if info then
                            local exported = {id=info.id, name=info.name, pickup=info.pickup, status=info.status}
                            if not accept(exported, 100) then break end
                            row.steps[#row.steps+1] = exported; totalSteps = totalSteps + 1
                        end
                    end
                    entry.quests[#entry.quests+1] = row; total = total + 1
                end
            end
            out[#out+1] = entry
        end
    end
    return out
end
