-- Character sections of the relevé (addon 0.6). Read-only game API calls: nothing in the
-- player's interface is expanded, collapsed, filtered or changed.
local S = {}
LaTaverneAPI.Sections = S
local bank -- last bank reading of this session; the bank can only be read while it is open
local bankOpen = false

local function safe(fn, ...)
    if type(fn) ~= "function" then return nil end
    local ok, a, b, c, d, e, f, g, h, i, j, k, l, m, n = pcall(fn, ...)
    if ok then return a, b, c, d, e, f, g, h, i, j, k, l, m, n end
end
-- JSON has no NaN or infinity; drop them instead of writing an invalid export.
local function num(x, decimals)
    x = tonumber(x)
    if not x or x ~= x or x == math.huge or x == -math.huge then return nil end
    if decimals then
        local f = 10 ^ decimals
        return math.floor(x * f + 0.5) / f
    end
    return x
end
local function text(x, max)
    if type(x) ~= "string" then return nil end
    x = x:gsub("[%z\1-\31]", "")
    if #x > (max or 200) then x = x:sub(1, max or 200) end
    return x
end
function S.ItemString(link)
    return type(link) == "string" and link:match("item:[%-%d:]+") or nil
end

local function readContainers(array, bags)
    local out = array()
    local C = C_Container
    if not (C and C.GetContainerNumSlots and C.GetContainerItemInfo) then return out end
    for _, bag in ipairs(bags) do
        for slot = 1, math.min(tonumber(safe(C.GetContainerNumSlots, bag)) or 0, 40) do
            local info = safe(C.GetContainerItemInfo, bag, slot)
            if type(info) == "table" and info.itemID then
                local link = info.hyperlink
                out[#out + 1] = { id = info.itemID, bag = bag, slot = slot, count = info.stackCount or 1,
                    name = type(link) == "string" and link:match("%[(.-)%]") or ("Objet " .. info.itemID),
                    itemString = S.ItemString(link) }
            end
        end
    end
    return out
end
function S.ReadBank(array)
    local first = (NUM_BAG_SLOTS or 4) + 1
    local list = { BANK_CONTAINER or -1 }
    for bag = first, first + (NUM_BANKBAGSLOTS or 6) - 1 do list[#list + 1] = bag end
    local items = readContainers(array, list)
    if #items > 0 then bank = items; S.bankReadAt = GetServerTime() end
end
function S.OnEvent(event, array)
    if event == "BANKFRAME_OPENED" then bankOpen = true; S.ReadBank(array); return true end
    if event == "BANKFRAME_CLOSED" then bankOpen = false; return false end
    if event == "PLAYERBANKSLOTS_CHANGED" and bankOpen then S.ReadBank(array); return true end
    return false
end

local readers = {}
function readers.money(s)
    if not GetMoney then return false end
    s.money = num(GetMoney())
end
function readers.xp(s)
    if not UnitXP then return false end
    local max = num(UnitXPMax and UnitXPMax("player"))
    if max and max > 0 then
        s.xp = { current = num(UnitXP("player")) or 0, max = max, rested = num(GetXPExhaustion and GetXPExhaustion()) or 0 }
    end
end
function readers.position(s)
    local M = C_Map
    if not (M and M.GetBestMapForUnit) then return false end
    local map = safe(M.GetBestMapForUnit, "player")
    if not map then return end
    local p = { uiMapID = map, zone = text(GetZoneText and GetZoneText()) or "",
        subZone = text(GetSubZoneText and GetSubZoneText()) or "" }
    local pos = safe(M.GetPlayerMapPosition, map, "player")
    if pos then
        local x, y
        if pos.GetXY then x, y = pos:GetXY() else x, y = pos.x, pos.y end
        -- Same 0-100 scale as Polestar coordinates.
        p.x, p.y = num((x or 0) * 100, 2), num((y or 0) * 100, 2)
    end
    s.position = p
end
function readers.skills(s, array)
    if not (GetNumSkillLines and GetSkillLineInfo) then return false end
    local header = ""
    for i = 1, math.min(tonumber(safe(GetNumSkillLines)) or 0, 80) do
        local name, isHeader, _, rank, _, modifier, maxRank = safe(GetSkillLineInfo, i)
        if name then
            if isHeader then header = text(name, 80) or ""
            else
                s.skills[#s.skills + 1] = { name = text(name, 80), category = header,
                    rank = num(rank) or 0, bonus = num(modifier) or 0, maxRank = num(maxRank) or 0 }
            end
        end
    end
end
-- One row of the reputation list, whatever the client: the modern C_Reputation table
-- (WoW Forever) or the Classic GetFactionInfo values.
local function factionRow(i)
    local R = C_Reputation
    if R and R.GetFactionDataByIndex then
        local d = safe(R.GetFactionDataByIndex, i)
        if type(d) ~= "table" then return nil end
        return d.name, d.reaction, d.currentReactionThreshold, d.nextReactionThreshold, d.currentStanding,
            d.isHeader, d.isCollapsed, d.isHeaderWithRep, d.factionID
    end
    local name, _, standing, barMin, barMax, value, _, _, isHeader, isCollapsed, hasRep, _, _, factionID = safe(GetFactionInfo, i)
    return name, standing, barMin, barMax, value, isHeader, isCollapsed, hasRep, factionID
end
function readers.reputations(s, array)
    local count
    if C_Reputation and C_Reputation.GetNumFactions and C_Reputation.GetFactionDataByIndex then
        count = safe(C_Reputation.GetNumFactions)
    elseif GetNumFactions and GetFactionInfo then
        count = safe(GetNumFactions)
    else
        return false
    end
    -- The count failing means the list could not be read (reported), not that it is empty.
    if count == nil then error("reputation count unavailable") end
    local header, collapsed = "", false
    for i = 1, math.min(tonumber(count) or 0, 300) do
        local name, standing, barMin, barMax, value, isHeader, isCollapsed, hasRep, factionID = factionRow(i)
        if name then
            if isHeader and isCollapsed then collapsed = true end
            -- A header names the category of the factions under it, even when it has its own reputation.
            if isHeader then header = text(name, 80) or "" end
            if not isHeader or hasRep then
                s.reputations[#s.reputations + 1] = { id = num(factionID) or 0, name = text(name, 80),
                    category = header, standing = num(standing) or 0,
                    standingLabel = text(_G["FACTION_STANDING_LABEL" .. tostring(standing)], 40) or "",
                    min = num(barMin) or 0, max = num(barMax) or 0, value = num(value) or 0 }
            end
        end
    end
    -- Collapsed categories hide their factions; they are never expanded on the player's behalf.
    if collapsed then s.notes[#s.notes + 1] = "réputations repliées non relues" end
end
function readers.questsCompleted(s, array)
    local ids = {}
    if C_QuestLog and C_QuestLog.GetAllCompletedQuestIDs then
        for _, id in ipairs(safe(C_QuestLog.GetAllCompletedQuestIDs) or {}) do ids[#ids + 1] = id end
    elseif GetQuestsCompleted then
        for id, done in pairs(safe(GetQuestsCompleted, {}) or {}) do
            if done then ids[#ids + 1] = id end
        end
    else
        return false
    end
    table.sort(ids)
    for i = 1, math.min(#ids, 30000) do
        local id = num(ids[i])
        if id then s.questsCompleted[#s.questsCompleted + 1] = id end
    end
end
function readers.questLog(s, array)
    local classic = GetNumQuestLogEntries and GetQuestLogTitle
    local modern = C_QuestLog and C_QuestLog.GetNumQuestLogEntries and C_QuestLog.GetInfo
    if not classic and not modern then return false end
    local count = tonumber(classic and safe(GetNumQuestLogEntries) or safe(C_QuestLog.GetNumQuestLogEntries)) or 0
    local zone = ""
    for i = 1, math.min(count, 60) do
        local q
        if classic then
            local title, level, _, isHeader, _, isComplete, _, questID = safe(GetQuestLogTitle, i)
            if title then q = { title = title, level = level, header = isHeader, complete = isComplete, id = questID } end
        else
            local info = safe(C_QuestLog.GetInfo, i)
            if type(info) == "table" then
                q = { title = info.title, level = info.level, header = info.isHeader, id = info.questID,
                    complete = safe(C_QuestLog.IsComplete, info.questID) and 1 or nil }
            end
        end
        if q and q.header then zone = text(q.title, 80) or ""
        elseif q and q.title and #s.questLog < 35 then
            local entry = { id = num(q.id) or 0, title = text(q.title, 120), level = num(q.level) or 0, zone = zone,
                complete = q.complete == 1 or q.complete == true, failed = q.complete == -1, objectives = array() }
            if classic and GetNumQuestLeaderBoards and GetQuestLogLeaderBoard then
                for j = 1, math.min(tonumber(safe(GetNumQuestLeaderBoards, i)) or 0, 10) do
                    local desc, _, finished = safe(GetQuestLogLeaderBoard, j, i)
                    if desc then entry.objectives[#entry.objectives + 1] = { text = text(desc, 160), done = finished and true or false } end
                end
            elseif C_QuestLog.GetQuestObjectives and entry.id > 0 then
                for j, o in ipairs(safe(C_QuestLog.GetQuestObjectives, entry.id) or {}) do
                    if j > 10 then break end
                    entry.objectives[#entry.objectives + 1] = { text = text(o.text, 160) or "", done = o.finished and true or false }
                end
            end
            s.questLog[#s.questLog + 1] = entry
        end
    end
end
function readers.talents(s, array)
    if not (GetNumTalentTabs and GetTalentTabInfo and GetNumTalents and GetTalentInfo) then return false end
    for tab = 1, math.min(tonumber(safe(GetNumTalentTabs)) or 0, 5) do
        local a, b, c, d, e = safe(GetTalentTabInfo, tab)
        -- Classic: name, icon, pointsSpent, file. Later clients: id, name, description, icon, pointsSpent.
        local name, points = a, c
        if type(a) == "number" and type(b) == "string" then name, points = b, e end
        local t = { tab = tab, name = text(name, 80) or "", points = num(points) or 0, talents = array() }
        for i = 1, math.min(tonumber(safe(GetNumTalents, tab)) or 0, 40) do
            local tname, _, tier, column, rank, maxRank = safe(GetTalentInfo, tab, i)
            if tname and (num(rank) or 0) > 0 then
                t.talents[#t.talents + 1] = { index = i, name = text(tname, 80), tier = num(tier) or 0,
                    column = num(column) or 0, rank = num(rank), maxRank = num(maxRank) or 0 }
            end
        end
        s.talents[#s.talents + 1] = t
    end
end
function readers.spells(s, array)
    local B = C_SpellBook
    if not (GetNumSpellTabs and GetSpellTabInfo and GetSpellBookItemInfo)
        and B and B.GetNumSpellBookSkillLines and B.GetSpellBookSkillLineInfo and B.GetSpellBookItemInfo then
        -- Modern spellbook (WoW Forever): tables instead of values.
        local bank = Enum and Enum.SpellBookSpellBank and Enum.SpellBookSpellBank.Player or 0
        local spellType = Enum and Enum.SpellBookItemType and Enum.SpellBookItemType.Spell or 1
        for tab = 1, math.min(tonumber(safe(B.GetNumSpellBookSkillLines)) or 0, 8) do
            local line = safe(B.GetSpellBookSkillLineInfo, tab)
            if type(line) == "table" then
                local offset = tonumber(line.itemIndexOffset) or 0
                for i = offset + 1, offset + math.min(tonumber(line.numSpellBookItems) or 0, 200) do
                    local item = safe(B.GetSpellBookItemInfo, i, bank)
                    if type(item) == "table" and item.itemType == spellType and num(item.spellID) and #s.spells < 600 then
                        s.spells[#s.spells + 1] = { id = num(item.spellID), name = text(item.name, 80) or "",
                            rank = text(item.subName, 40) or "", tab = text(line.name, 80) or "" }
                    end
                end
            end
        end
        return
    end
    if not (GetNumSpellTabs and GetSpellTabInfo and GetSpellBookItemInfo) then return false end
    for tab = 1, math.min(tonumber(safe(GetNumSpellTabs)) or 0, 8) do
        local tabName, _, offset, count = safe(GetSpellTabInfo, tab)
        for i = (offset or 0) + 1, (offset or 0) + math.min(count or 0, 200) do
            local kind, id = safe(GetSpellBookItemInfo, i, BOOKTYPE_SPELL or "spell")
            if kind == "SPELL" and num(id) and #s.spells < 600 then
                local name, rank = safe(GetSpellBookItemName, i, BOOKTYPE_SPELL or "spell")
                s.spells[#s.spells + 1] = { id = num(id), name = text(name, 80) or "", rank = text(rank, 40) or "",
                    tab = text(tabName, 80) or "" }
            end
        end
    end
end
function readers.currencies(s, array)
    local C = C_CurrencyInfo
    if C and C.GetCurrencyListSize and C.GetCurrencyListInfo then
        for i = 1, math.min(tonumber(safe(C.GetCurrencyListSize)) or 0, 100) do
            local info = safe(C.GetCurrencyListInfo, i)
            if type(info) == "table" and not info.isHeader and info.name then
                local link = safe(C.GetCurrencyListLink, i)
                s.currencies[#s.currencies + 1] = { name = text(info.name, 80), quantity = num(info.quantity) or 0,
                    id = num(info.currencyID) or num(type(link) == "string" and link:match("currency:(%d+)")) or 0,
                    max = num(info.maxQuantity) or 0 }
            end
        end
    elseif GetCurrencyListSize and GetCurrencyListInfo then
        for i = 1, math.min(tonumber(safe(GetCurrencyListSize)) or 0, 100) do
            local name, isHeader, _, _, _, count, _, maximum = safe(GetCurrencyListInfo, i)
            if name and not isHeader then
                s.currencies[#s.currencies + 1] = { name = text(name, 80), quantity = num(count) or 0, id = 0,
                    max = num(maximum) or 0 }
            end
        end
    else
        return false
    end
end
function readers.stats(s)
    if not UnitArmor then return false end
    local base, effective = safe(UnitArmor, "player")
    local armor = num(effective or base)
    if not armor or armor <= 0 then return end
    local st = { armor = armor }
    local defBase, defMod = safe(UnitDefense, "player")
    if defBase then st.defense = (num(defBase) or 0) + (num(defMod) or 0) end
    st.dodge = num(safe(GetDodgeChance), 2)
    st.parry = num(safe(GetParryChance), 2)
    st.block = num(safe(GetBlockChance), 2)
    st.blockValue = num(safe(GetShieldBlock))
    for index, key in ipairs({ "strength", "agility", "stamina", "intellect", "spirit" }) do
        local a, b = safe(UnitStat, "player", index)
        st[key] = num(b or a)
    end
    st.health = num(safe(UnitHealthMax, "player"))
    s.stats = st
end

local ORDER = { "money", "xp", "position", "skills", "reputations", "questsCompleted", "questLog",
    "talents", "spells", "currencies", "stats" }
local LABELS = { money = "argent", xp = "expérience", position = "position", skills = "compétences",
    reputations = "réputations", questsCompleted = "quêtes terminées", questLog = "journal de quêtes",
    talents = "talents", spells = "sorts", currencies = "monnaies", stats = "caractéristiques" }
local LISTS = { skills = true, reputations = true, questsCompleted = true, questLog = true,
    talents = true, spells = true, currencies = true }

-- Fills s with every section; returns the labels of absent APIs and reading notes.
function S.Read(s, array)
    local missing = {}
    s.notes = {}
    for key in pairs(LISTS) do s[key] = array() end
    for _, key in ipairs(ORDER) do
        local ok, result = pcall(readers[key], s, array)
        if not ok then
            s.notes[#s.notes + 1] = LABELS[key] .. " illisibles"
            if LISTS[key] then s[key] = array() else s[key] = nil end
        elseif result == false then
            missing[#missing + 1] = LABELS[key]
        end
    end
    s.bank = bank or array()
    local notes = s.notes
    s.notes = nil
    return missing, notes
end

-- A writ by its name: "Commission d’artisan : …" (French), "Craftsman's Writ - …" or "Writ …"
-- (English). Never a word that only contains "writ" ("Writhing …").
function S.IsWrit(name)
    local lower = type(name) == "string" and name:lower() or ""
    return lower:find("^commission") ~= nil or lower:find("^writ ") ~= nil
        or lower:find("craftsman's writ", 1, true) ~= nil
end
-- Writs are derived from the (merged) bags: never stale when the bags are current.
function S.Writs(s, array)
    local inLog = {}
    for _, q in ipairs(s.questLog or {}) do if q.title then inLog[q.title:lower()] = true end end
    local writs = array()
    for _, it in ipairs(s.bags or {}) do
        local name = type(it.name) == "string" and it.name or ""
        local lower = name:lower()
        if S.IsWrit(name) then
            writs[#writs + 1] = { id = it.id, name = name, count = it.count or 1, bag = it.bag, slot = it.slot,
                inQuestLog = inLog[lower] or false }
        end
    end
    return writs
end
