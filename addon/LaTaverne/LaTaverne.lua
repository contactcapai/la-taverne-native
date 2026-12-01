-- Original La Taverne addon. No external code, network or gameplay automation.
-- Only a JSON string is saved; the desktop client never executes Lua.
local frame = CreateFrame("Frame")
local ready, pending, collecting = false, false, false
local lastAutomatic = -10
LaTaverneAPI = {}
local arrayMT = {}
local function array() return setmetatable({}, arrayMT) end
local function quote(value)
    return '"' .. tostring(value):gsub('[%z\1-\31\\"]', function(c)
        if c == '"' then return '\\"' end
        if c == '\\' then return '\\\\' end
        return string.format('\\u%04x', string.byte(c))
    end) .. '"'
end
local function json(value)
    local kind = type(value)
    if kind == "string" then return quote(value) end
    if kind == "number" then return tostring(value) end
    if kind == "boolean" then return value and "true" or "false" end
    if kind ~= "table" then return "null" end
    local out = {}
    if getmetatable(value) == arrayMT then
        for _, v in ipairs(value) do out[#out + 1] = json(v) end
        return '[' .. table.concat(out, ',') .. ']'
    end
    for k, v in pairs(value) do out[#out + 1] = quote(k) .. ':' .. json(v) end
    table.sort(out)
    return '{' .. table.concat(out, ',') .. '}'
end
-- Reads back our own previous export (same character) so a capture can be merged with it.
-- Arrays come back with arrayMT, so re-encoding gives the same JSON shape.
local ESCAPES = { ['"'] = '"', ['\\'] = '\\', ['/'] = '/', b = '\b', f = '\f', n = '\n', r = '\r', t = '\t' }
local function utf8(c)
    if c < 0x80 then return string.char(c) end
    if c < 0x800 then return string.char(0xC0 + math.floor(c / 64), 0x80 + c % 64) end
    if c < 0x10000 then
        return string.char(0xE0 + math.floor(c / 4096), 0x80 + math.floor(c / 64) % 64, 0x80 + c % 64)
    end
    return string.char(0xF0 + math.floor(c / 262144), 0x80 + math.floor(c / 4096) % 64,
        0x80 + math.floor(c / 64) % 64, 0x80 + c % 64)
end
local function decode(text)
    local pos, depth = 1, 0
    local function skip() pos = text:find('[^ \t\r\n]', pos) or #text + 1 end
    local function str()
        local out, i = {}, pos + 1
        while true do
            local s = text:find('["\\]', i)
            if not s then error("unterminated string") end
            out[#out + 1] = text:sub(i, s - 1)
            if text:sub(s, s) == '"' then pos = s + 1; return table.concat(out) end
            local esc = text:sub(s + 1, s + 1)
            if esc == "u" then
                local code = tonumber(text:sub(s + 2, s + 5), 16) or error("bad escape")
                i = s + 6
                if code >= 0xD800 and code <= 0xDBFF and text:sub(i, i + 1) == "\\u" then
                    local low = tonumber(text:sub(i + 2, i + 5), 16)
                    if low and low >= 0xDC00 and low <= 0xDFFF then
                        code = 0x10000 + (code - 0xD800) * 0x400 + (low - 0xDC00); i = i + 6
                    end
                end
                out[#out + 1] = utf8(code)
            else
                out[#out + 1] = ESCAPES[esc] or error("bad escape"); i = s + 2
            end
        end
    end
    local value
    local function container(close, result, readKey)
        depth = depth + 1
        if depth > 32 then error("too deep") end
        pos = pos + 1; skip()
        if text:sub(pos, pos) == close then pos = pos + 1; depth = depth - 1; return result end
        while true do
            skip()
            if readKey then
                if text:sub(pos, pos) ~= '"' then error("expected key") end
                local key = str(); skip()
                if text:sub(pos, pos) ~= ':' then error("expected colon") end
                pos = pos + 1
                result[key] = value()
            else
                local v = value()
                if v ~= nil then result[#result + 1] = v end
            end
            skip()
            local sep = text:sub(pos, pos); pos = pos + 1
            if sep == close then depth = depth - 1; return result end
            if sep ~= ',' then error("expected comma") end
        end
    end
    value = function()
        skip()
        local c = text:sub(pos, pos)
        if c == '{' then return container('}', {}, true) end
        if c == '[' then return container(']', array(), false) end
        if c == '"' then return str() end
        if text:sub(pos, pos + 3) == "true" then pos = pos + 4; return true end
        if text:sub(pos, pos + 4) == "false" then pos = pos + 5; return false end
        if text:sub(pos, pos + 3) == "null" then pos = pos + 4; return nil end
        local number = text:match('^-?%d+%.?%d*[eE]?[+-]?%d*', pos)
        if not number or not tonumber(number) then error("bad value") end
        pos = pos + #number
        return tonumber(number)
    end
    local result = value(); skip()
    if pos <= #text then error("trailing data") end
    return result
end
LaTaverneAPI.Decode = decode
-- Previous export of this character: this session's last capture, or the saved one read once.
local savedPrevious
local function previousSnapshot(guid)
    local prev = LaTaverneAPI.snapshot
    if not prev then
        if savedPrevious == nil then
            savedPrevious = false
            if type(LaTaverneExport) == "string" then
                local ok, decoded = pcall(decode, LaTaverneExport)
                if ok and type(decoded) == "table" then savedPrevious = decoded end
            end
        end
        prev = savedPrevious or nil
    end
    if type(prev) == "table" and prev.guid == guid and prev.schemaVersion == 1 then return prev end
end
local function filled(list) return type(list) == "table" and #list > 0 end
local function stampOf(prev, key)
    local stamps = prev and prev.fieldCapturedAt
    if type(stamps) == "table" and type(stamps[key]) == "number" then return stamps[key] end
    -- Exports before 0.5.4 carry only the global date.
    return prev and tonumber(prev.capturedAt) or nil
end
local function anyPoints(talents)
    for _, t in ipairs(talents) do if (tonumber(t.points) or 0) > 0 then return true end end
    return false
end
-- Sections replaced as a whole when the new reading has something, kept otherwise.
-- A custom test says what "something" is (talent tabs answer with zero points at logout).
local SECTIONS = {
    { "equipment", "équipement" }, { "bags", "sacs" }, { "professions", "métiers" },
    -- The bank is only readable at the banker: keeping it is the normal case, not worth a warning.
    { "bank", "banque", nil, true },
    { "skills", "compétences" }, { "questsCompleted", "quêtes terminées" }, { "questLog", "journal de quêtes" },
    { "talents", "talents", anyPoints }, { "spells", "sorts" }, { "currencies", "monnaies" },
    -- Lockouts may be read empty at logout; the application hides the ones past their reset.
    { "lockouts", "verrous d’instance", nil, true },
}
-- Single values: kept when this reading could not get them.
local VALUES = { "money", "xp", "position", "stats", "spec" }
-- At PLAYER_LOGOUT the WoW Forever client answers 0 for the money, and quest titles without level,
-- objectives or completion (seen on Groki, 1 Dec 2026). Those keep the session's last reading,
-- which the money and quest events keep current.
local LOGOUT_KEPT = { money = true, questLog = true }
local function mergeReputations(s, prev)
    local fresh, old = s.reputations or array(), prev and prev.reputations or {}
    local key = function(r) return (tonumber(r.id) or 0) > 0 and r.id or r.name end
    local seen, merged = {}, array()
    -- Each faction carries its own date: kept ones may be older than the rest.
    for _, r in ipairs(fresh) do r.capturedAt = s.capturedAt; seen[key(r)] = true; merged[#merged + 1] = r end
    local kept = false
    -- Factions hidden by a collapsed category (or unreadable at logout) keep their last value.
    for _, r in ipairs(old) do
        if type(r) == "table" and not seen[key(r)] and #merged < 300 then
            seen[key(r)] = true; merged[#merged + 1] = r; kept = true
        end
    end
    if #fresh > 0 then s.fieldCapturedAt.reputations = s.capturedAt
    elseif kept then s.fieldCapturedAt.reputations = stampOf(prev, "reputations") end
    s.reputations = merged
    return #fresh == 0 and kept
end
-- Field-by-field merge: an empty or missing section never replaces a filled one
-- (at PLAYER_LOGOUT the inventory, bag and profession APIs answer empty).
local function mergeSnapshot(s, prev, atLogout)
    s.fieldCapturedAt = {}
    local keptLabels = {}
    local quiet = {}
    if atLogout and prev then
        for key in pairs(LOGOUT_KEPT) do
            local old = prev[key]
            if (type(old) == "table" and filled(old)) or (type(old) ~= "table" and old ~= nil) then
                s[key] = nil; quiet[key] = true
            end
        end
    end
    for _, section in ipairs(SECTIONS) do
        local key, label, test = section[1], section[2], section[3] or filled
        if type(s[key]) == "table" and test(s[key]) then
            s.fieldCapturedAt[key] = s.capturedAt
        elseif prev and type(prev[key]) == "table" and test(prev[key]) then
            s[key] = prev[key]
            s.fieldCapturedAt[key] = stampOf(prev, key)
            if not section[4] and not quiet[key] then keptLabels[#keptLabels + 1] = label end
        end
    end
    for _, key in ipairs(VALUES) do
        if s[key] ~= nil then s.fieldCapturedAt[key] = s.capturedAt
        elseif prev and prev[key] ~= nil then
            s[key] = prev[key]; s.fieldCapturedAt[key] = stampOf(prev, key)
        end
    end
    if mergeReputations(s, prev) then keptLabels[#keptLabels + 1] = "réputations" end
    if #keptLabels > 0 then
        s.warnings[#s.warnings + 1] = "Vide à ce relevé, dernier relevé conservé : " .. table.concat(keptLabels, ", ") .. "."
    end
    local fresh = type(s.economy) == "table" and s.economy or {}
    local old = prev and type(prev.economy) == "table" and prev.economy or {}
    -- Recipes: the latest profession-window reading wins per id; recipes not read again are kept.
    local recipes, seen, keptRecipes = array(), {}, false
    for _, list in ipairs({ fresh.recipes or {}, old.recipes or {} }) do
        for _, r in ipairs(list) do
            if type(r) == "table" and r.id and not seen[r.id] and #recipes < 500 then
                seen[r.id] = true
                recipes[#recipes + 1] = r
                if list ~= fresh.recipes then keptRecipes = true end
            end
        end
    end
    -- Prices: union by market and id, most recent observation wins, 400 most recent kept.
    local byKey, freshPrices = {}, filled(fresh.prices)
    for _, list in ipairs({ old.prices or {}, fresh.prices or {} }) do
        for _, p in ipairs(list) do
            if type(p) == "table" and p.id and type(p.capturedAt) == "number" then
                local key = tostring(p.market) .. "\0" .. tostring(p.id)
                if not byKey[key] or byKey[key].capturedAt <= p.capturedAt then byKey[key] = p end
            end
        end
    end
    local sorted = {}
    for _, p in pairs(byKey) do sorted[#sorted + 1] = p end
    table.sort(sorted, function(a, b)
        if a.capturedAt ~= b.capturedAt then return a.capturedAt > b.capturedAt end
        if a.id ~= b.id then return a.id < b.id end
        return tostring(a.market) < tostring(b.market)
    end)
    local prices = array()
    for i = 1, math.min(#sorted, 400) do prices[i] = sorted[i] end
    if filled(fresh.recipes) then s.fieldCapturedAt.recipes = s.capturedAt
    elseif keptRecipes then s.fieldCapturedAt.recipes = stampOf(prev, "recipes") end
    if freshPrices then s.fieldCapturedAt.prices = s.capturedAt
    elseif #prices > 0 then s.fieldCapturedAt.prices = stampOf(prev, "prices") end
    if s.economy or #recipes > 0 or #prices > 0 then s.economy = { recipes = recipes, prices = prices } end
end
local function message(text)
    DEFAULT_CHAT_FRAME:AddMessage("|cffdab265La Taverne :|r " .. text)
end
local function item(id, link, slot, count)
    local name = link and link:match('%[(.-)%]')
    -- itemString keeps enchant and random suffix ("item:id:enchant:...").
    local itemString = type(link) == "string" and link:match("item:[%-%d:]+") or nil
    return { id = id, name = name or ("Objet " .. tostring(id)), slot = slot, count = count or 1, itemString = itemString }
end
local function capture(atLogout)
    if not ready or (InCombatLockdown and InCombatLockdown()) then return false end
    local name, realm = UnitFullName("player")
    local guid = UnitGUID("player")
    if not name or not guid then return false end
    local _, _, _, interface = GetBuildInfo()
    local s = {
        schemaVersion = 1, addonVersion = "0.7.0", capturedAt = GetServerTime(),
        interface = interface, guid = guid, name = name, realm = realm or GetRealmName(),
        level = UnitLevel("player"), race = UnitRace("player"),
        className = UnitClass("player"), faction = UnitFactionGroup("player") or "",
        -- Language-independent tokens (0.7): "PALADIN", "Scourge"; sex 2 male, 3 female.
        classFile = select(2, UnitClass("player")) or "", raceFile = select(2, UnitRace("player")) or "",
        sex = UnitSex and UnitSex("player") or nil,
        guild = GetGuildInfo("player") or "", equipment = array(), bags = array(),
        professions = array(), warnings = array(), sources = {},
    }
    for slot = 1, 19 do
        local id = GetInventoryItemID("player", slot)
        if id then
            local entry = item(id, GetInventoryItemLink("player", slot), slot, 1)
            if GetInventoryItemDurability then
                local current, maximum = GetInventoryItemDurability(slot)
                if maximum and maximum > 0 then entry.durability, entry.durabilityMax = current, maximum end
            end
            s.equipment[#s.equipment + 1] = entry
        end
    end
    if C_Container and C_Container.GetContainerNumSlots and C_Container.GetContainerItemInfo then
        local lastBag = NUM_TOTAL_EQUIPPED_BAG_SLOTS or NUM_BAG_SLOTS or 4
        for bag = 0, math.min(lastBag, 5) do
            for slot = 1, C_Container.GetContainerNumSlots(bag) do
                local info = C_Container.GetContainerItemInfo(bag, slot)
                if info and info.itemID then
                    local entry = item(info.itemID, info.hyperlink, slot, info.stackCount)
                    entry.bag = bag
                    s.bags[#s.bags + 1] = entry
                end
            end
        end
    else
        s.warnings[#s.warnings + 1] = "API des sacs indisponible sur ce client."
    end
    local modern = GetProfessions and GetProfessionInfo
    local classic = GetNumSkillLines and GetSkillLineInfo
    if modern then
        local indices = { GetProfessions() }
        -- Slots can be nil (e.g. no second profession); ipairs would lose secondary skills.
        for i = 1, 6 do
            if indices[i] then
                local skillName, _, rank, maxRank, _, _, skillID = GetProfessionInfo(indices[i])
                if skillName then
                    s.professions[#s.professions + 1] = { name = skillName, rank = rank or 0,
                        maxRank = maxRank or 0, id = skillID or 0 }
                end
            end
        end
    end
    if #s.professions == 0 and classic then
        -- Classic 1.15 fallback: professions and secondary skills are the abandonable skill lines.
        -- Header names are localized, so they are not used.
        for i = 1, math.min(tonumber(GetNumSkillLines()) or 0, 80) do
            local skillName, isHeader, _, rank, _, _, maxRank, abandonable = GetSkillLineInfo(i)
            if skillName and not isHeader and abandonable then
                s.professions[#s.professions + 1] = { name = skillName, rank = rank or 0,
                    maxRank = maxRank or 0, id = 0 }
            end
        end
    end
    if not modern and not classic then
        s.warnings[#s.warnings + 1] = "API des metiers indisponible sur ce client."
    end
    if LaTaverneAPI.Sections then
        local ok, missing, notes = pcall(LaTaverneAPI.Sections.Read, s, array)
        if not ok then
            s.warnings[#s.warnings + 1] = "Sections du personnage : relevé impossible, dernier relevé conservé."
        else
            if #missing > 0 then
                s.warnings[#s.warnings + 1] = "API absentes sur ce client : " .. table.concat(missing, ", ") .. "."
            end
            if #notes > 0 then
                s.warnings[#s.warnings + 1] = "Relevé partiel : " .. table.concat(notes, ", ") .. "."
            end
        end
    end
    if LaTaverneAPI.Dungeons then
        local ok, dungeons = pcall(LaTaverneAPI.Dungeons, array)
        if ok then
            s.dungeons = dungeons
            -- Credit: these rows are read from the player's installed addon, never bundled.
            if #dungeons > 0 then s.sources.dungeons = "ForeverDungeonJournal" end
        else
            LaTaverneAPI.journalState = "error"
            s.warnings[#s.warnings + 1] = "Dungeon Journal : passerelle indisponible."
        end
    end
    if LaTaverneAPI.journalState == "partial" then
        s.warnings[#s.warnings + 1] = "Dungeon Journal : catalogue partiel pour respecter la limite du relevé."
    end
    if LaTaverneAPI.Economy then
        local ok, economy = pcall(LaTaverneAPI.Economy, array, s.bags)
        if ok then s.economy = economy
        else s.warnings[#s.warnings + 1] = "Atelier : relevé indisponible, ouvrez le métier puis réessayez." end
    end
    if LaTaverneAPI.diag then s.diag = LaTaverneAPI.diag end
    mergeSnapshot(s, previousSnapshot(guid), atLogout)
    if LaTaverneAPI.Sections then
        s.writs = LaTaverneAPI.Sections.Writs(s, array)
        s.fieldCapturedAt.writs = s.fieldCapturedAt.bags
        -- The bank is dated when it was read at the banker, not when it was written.
        if s.fieldCapturedAt.bank == s.capturedAt and LaTaverneAPI.Sections.bankReadAt then
            s.fieldCapturedAt.bank = LaTaverneAPI.Sections.bankReadAt
        end
    end
    -- Reserve room for the saved-variable wrapper and the minimap setting.
    -- This is the escaped string size, not just the unescaped JSON size.
    -- Optional sections are dropped one by one; the character core always stays.
    local SHEDDING = {
        { "dungeons", "Dungeon Journal trop volumineux : équipement, sacs et métiers conservés." },
        { "spells", "Relevé trop volumineux : sorts omis." },
        { "questsCompleted", "Relevé trop volumineux : quêtes terminées omises." },
        { "economy", "Atelier trop volumineux : dernier relevé conservé dans l’application." },
    }
    local function encode()
        -- The application accepts at most 10 warnings.
        while #s.warnings > 10 do table.remove(s.warnings, #s.warnings - 1) end
        return json(s)
    end
    local payload = encode()
    for _, shed in ipairs(SHEDDING) do
        if #quote(payload) <= 1900000 then break end
        if s[shed[1]] then
            s[shed[1]] = nil
            if shed[1] == "dungeons" then LaTaverneAPI.journalState = "error" end
            s.warnings[#s.warnings + 1] = shed[2]
            payload = encode()
        end
    end
    if #quote(payload) > 1900000 then error("Export too large") end
    LaTaverneExport = payload
    LaTaverneAPI.snapshot = s
    return true
end
local function safeCapture(atLogout)
    if collecting then return false end
    collecting = true
    local ok, result = pcall(capture, atLogout)
    collecting = false
    if not ok then
        LaTaverneAPI.lastError = "Relevé impossible ; le dernier relevé est conservé."
        message(LaTaverneAPI.lastError)
        return false
    end
    if result then LaTaverneAPI.lastError = nil end
    return result
end
local function schedule()
    if pending or collecting then return end
    pending = true
    local now = GetTime and GetTime() or 0
    local delay = math.max(2, 10 - (now - lastAutomatic))
    C_Timer.After(delay, function()
        pending = false
        if safeCapture() then lastAutomatic = GetTime and GetTime() or 0 end
    end)
end
frame:RegisterEvent("PLAYER_LOGIN")
frame:RegisterEvent("PLAYER_LOGOUT")
frame:RegisterEvent("PLAYER_EQUIPMENT_CHANGED")
frame:RegisterEvent("BAG_UPDATE_DELAYED")
frame:RegisterEvent("SKILL_LINES_CHANGED")
frame:RegisterEvent("PLAYER_LEVEL_UP")
frame:RegisterEvent("QUEST_LOG_UPDATE")
frame:RegisterEvent("PLAYER_REGEN_ENABLED")
-- 0.6 sections. Unknown events raise an error on some clients, hence pcall.
for _, event in ipairs({ "PLAYER_MONEY", "UPDATE_FACTION", "CHARACTER_POINTS_CHANGED", "LEARNED_SPELL_IN_TAB",
    "ZONE_CHANGED_NEW_AREA", "QUEST_TURNED_IN", "CURRENCY_DISPLAY_UPDATE",
    "BANKFRAME_OPENED", "BANKFRAME_CLOSED", "PLAYERBANKSLOTS_CHANGED" }) do
    pcall(frame.RegisterEvent, frame, event)
end
local BANK_EVENTS = { BANKFRAME_OPENED = true, BANKFRAME_CLOSED = true, PLAYERBANKSLOTS_CHANGED = true }
frame:SetScript("OnEvent", function(_, event)
    if event == "PLAYER_LOGIN" then ready = true; schedule()
    elseif event == "PLAYER_LOGOUT" then safeCapture(true)
    elseif BANK_EVENTS[event] then
        -- The bank is only readable while open: read it now, write it with the next capture.
        local sections = LaTaverneAPI.Sections
        local ok, changed = pcall(function() return sections and sections.OnEvent(event, array) end)
        if ok and changed then schedule() end
    else schedule() end
end)
-- Diagnostic, on explicit request only: which APIs this client exposes, which addons are
-- active, and whether one addon message whispered to ourselves comes back. Read-only otherwise.
local DIAG_APIS = {
    "C_Container.GetContainerItemInfo", "C_TradeSkillUI.GetRecipeInfo", "C_TradeSkillUI.GetRecipeSchematic",
    "C_AuctionHouse.GetBrowseResults", "C_QuestLog.IsOnQuest", "C_QuestLog.GetNumQuestLogEntries",
    "C_QuestLog.GetInfo", "C_Item.GetItemInfo", "GetItemInfo", "GetProfessions", "GetMoney",
    "GetInventoryItemDurability", "GetSavedInstanceInfo", "UnitXP", "C_Map.GetBestMapForUnit",
    "C_ChatInfo.SendAddonMessage", "C_ChatInfo.RegisterAddonMessagePrefix", "C_AddOns.IsAddOnLoaded",
    -- 0.6 sections: which reputation, spellbook, talent and skill APIs this client has.
    "C_Reputation.GetNumFactions", "C_Reputation.GetFactionDataByIndex", "GetNumFactions", "GetFactionInfo",
    "C_SpellBook.GetNumSpellBookSkillLines", "C_SpellBook.GetSpellBookItemInfo", "GetNumSpellTabs",
    "GetNumTalentTabs", "GetTalentInfo", "C_SpecializationInfo.GetTalentInfo", "C_ClassTalents.GetActiveConfigID",
    "C_Traits.GetConfigInfo", "GetNumSkillLines", "GetSkillLineInfo", "C_CurrencyInfo.GetCurrencyListInfo",
}
local function exists(path)
    local value = _G
    for part in path:gmatch("[^%.]+") do
        if type(value) ~= "table" then return false end
        value = value[part]
    end
    return value ~= nil
end
local diagFrame
function LaTaverneAPI.Diag()
    if InCombatLockdown and InCombatLockdown() then
        message("Attends la fin du combat pour lancer le diagnostic.")
        return false
    end
    local version, build, _, interface = GetBuildInfo()
    local d = { at = GetServerTime(), build = tostring(version or ""), buildNumber = tostring(build or ""),
        interface = tonumber(interface) or 0, projectId = tonumber(WOW_PROJECT_ID) or 0,
        apis = {}, addons = array(), comm = "no-api", commResult = "" }
    local present = 0
    for _, path in ipairs(DIAG_APIS) do
        local found = exists(path)
        d.apis[path] = found
        if found then present = present + 1 end
    end
    local addons = C_AddOns or {}
    local countOf = addons.GetNumAddOns or GetNumAddOns
    local nameOf = addons.GetAddOnInfo or GetAddOnInfo
    local loadedOf = addons.IsAddOnLoaded or IsAddOnLoaded
    if countOf and nameOf and loadedOf then
        local okCount, count = pcall(countOf)
        for i = 1, math.min(okCount and tonumber(count) or 0, 400) do
            local okName, name = pcall(nameOf, i)
            local okLoaded, loaded = pcall(loadedOf, i)
            -- Plain folder names only, so a cut can never split a multibyte character.
            if okName and okLoaded and loaded and type(name) == "string" and #name <= 60
                and not name:find("[^%w _%.!+%-]") and #d.addons < 100 then
                d.addons[#d.addons + 1] = name
            end
        end
    end
    local chat = C_ChatInfo
    if IsInInstance and IsInInstance() then
        d.comm = "instance"
    elseif chat and chat.SendAddonMessage and chat.RegisterAddonMessagePrefix and C_Timer and C_Timer.After then
        d.comm = "pending"
        if not diagFrame then
            diagFrame = CreateFrame("Frame")
            diagFrame:RegisterEvent("CHAT_MSG_ADDON")
            diagFrame:SetScript("OnEvent", function(_, _, prefix, text)
                pcall(function()
                    local current = LaTaverneAPI.diag
                    if prefix == "LaTaverne" and text == "diag" and current and current.comm == "pending" then
                        current.comm = "ok"
                        message("Diagnostic : message d'addon recu en retour.")
                    end
                end)
            end)
        end
        pcall(chat.RegisterAddonMessagePrefix, "LaTaverne")
        local okSend, result = pcall(chat.SendAddonMessage, "LaTaverne", "diag", "WHISPER", UnitName("player"))
        d.commResult = okSend and tostring(result) or "error"
        if not okSend then d.comm = "refused" end
        C_Timer.After(5, function()
            if LaTaverneAPI.diag == d and d.comm == "pending" then
                d.comm = "no-echo"
                message("Diagnostic : aucun message d'addon recu en retour.")
            end
        end)
    end
    LaTaverneAPI.diag = d
    message(string.format("Diagnostic : %d API sur %d, %d addons actifs. Attends 5 secondes, puis tape /taverne capture.",
        present, #DIAG_APIS, #d.addons))
    return true
end
SLASH_LATAVERNE1 = "/taverne"
function LaTaverneAPI.Export()
    if InCombatLockdown and InCombatLockdown() then
        message("Attends la fin du combat pour enregistrer le releve.")
        return false
    end
    if safeCapture() then ReloadUI(); return true end
    return false
end
local function size(list) return type(list) == "table" and #list or 0 end
function LaTaverneAPI.Summary(s)
    local eco = type(s.economy) == "table" and s.economy or {}
    local money = tonumber(s.money)
    local parts = {
        size(s.equipment) .. " objets portés", size(s.bags) .. " en sacs", size(s.bank) .. " en banque",
        size(s.professions) .. " métiers", size(eco.recipes) .. " recettes", size(eco.prices) .. " prix",
        size(s.reputations) .. " réputations", size(s.questsCompleted) .. " quêtes terminées",
        size(s.questLog) .. " quêtes en cours", size(s.spells) .. " sorts", size(s.currencies) .. " monnaies",
        size(s.writs) .. " commissions",
    }
    if money then
        parts[#parts + 1] = string.format("%d po %d pa %d pc", math.floor(money / 10000),
            math.floor(money / 100) % 100, money % 100)
    end
    return table.concat(parts, ", ")
end
-- /taverne releve: everything is read and summarised; writing to disk needs a reload,
-- which is only offered, never forced. The offer is the addon's own panel, never Blizzard's
-- StaticPopup: writing StaticPopupDialogs or showing a popup from an addon taints Blizzard's
-- popups, and the game then blocks their protected actions in the addon's name (0.6.1).
function LaTaverneAPI.Releve()
    if InCombatLockdown and InCombatLockdown() then
        message("Attends la fin du combat pour faire le relevé.")
        return false
    end
    if not safeCapture() then
        message("Relevé impossible pour l'instant ; le dernier relevé est conservé.")
        return false
    end
    message("Relevé : " .. LaTaverneAPI.Summary(LaTaverneAPI.snapshot) .. ".")
    for _, warning in ipairs(LaTaverneAPI.snapshot.warnings or {}) do message(warning) end
    if LaTaverneAPI.ShowPanel then
        LaTaverneAPI.ShowPanel()
        message("Pour l'écrire dans le fichier : « Actualiser pour La Taverne » dans la fenêtre, ou /reload.")
    else message("Tape /reload pour écrire le relevé dans le fichier.") end
    return true
end
SlashCmdList.LATAVERNE = function(command)
    if (command or ""):lower():match('^%s*capture%s*$') then
        LaTaverneAPI.Export() -- Explicit user action only.
    elseif (command or ""):lower():match('^%s*releve%s*$') or (command or ""):lower():match('^%s*relevé%s*$') then
        LaTaverneAPI.Releve() -- Explicit user action only.
    elseif (command or ""):lower():match('^%s*diag%s*$') then
        LaTaverneAPI.Diag() -- Explicit user action only.
    elseif (command or ""):lower():match('^%s*reset%s*$') and LaTaverneAPI.ResetUI then
        LaTaverneAPI.ResetUI()
    else
        if LaTaverneAPI.Toggle then LaTaverneAPI.Toggle()
        else message("/taverne releve : tout relever et afficher le résumé ; /taverne capture : relever et recharger.") end
    end
end
