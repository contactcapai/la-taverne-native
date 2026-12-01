-- Original, dependency-free minimap launcher and local-export panel.
local api = LaTaverneAPI
local panel, launcher, status, exportButton, journalButton
local dragging, ignoreClickUntil = false, 0
local function clock() return GetTime and GetTime() or 0 end
local function combat() return InCombatLockdown and InCombatLockdown() end
local function updateStatus()
    if not panel then return end
    local s = api.snapshot
    local text = "En attente du premier relevé…"
    if s then
        text = string.format("|cffdab265%s|r · %s · niveau %d\n\n%d objets équipés · %d piles dans les sacs · %d métiers\n\nRelevé en mémoire : %s",
            s.name, s.className, s.level, #s.equipment, #s.bags, #s.professions,
            date("%H:%M", s.capturedAt))
    end
    local journalText = ({ready="Prêt pour les quêtes de donjon", partial="Catalogue de quêtes partiel", error="Passerelle de quêtes à vérifier"})[api.journalState]
        or "Dungeon Journal : en attente ou non actif"
    text = text .. "\n" .. journalText
    text = text .. string.format("\n\nAtelier : %d recettes observées · %d prix\nOuvrez vos métiers, puis vos recherches AH.\nLes filtres en jeu peuvent limiter le relevé.", api.recipeCount or 0, api.priceCount or 0)
    if api.lastError then text = text .. "\n|cffffbb66" .. api.lastError .. "|r" end
    if combat() then text = text .. "\n\n|cffffbb66Actualisation disponible après le combat.|r" end
    status:SetText(text)
    exportButton:SetEnabled(not combat())
    if journalButton then journalButton:SetEnabled(type(SlashCmdList.FOREVERDUNGEONJOURNAL) == "function") end
end
function api.Toggle()
    if not panel then return end
    if panel:IsShown() then panel:Hide() else updateStatus(); panel:Show() end
end
function api.ShowPanel()
    if not panel then return end
    updateStatus(); panel:Show()
end
local function position()
    local angle = math.rad(LaTaverneSettings.angle)
    local x, y = math.cos(angle), math.sin(angle)
    if GetMinimapShape and GetMinimapShape() == "SQUARE" then
        local factor = math.max(math.abs(x), math.abs(y))
        x, y = x / factor, y / factor
    end
    -- Elliptic orbit also accommodates resized minimaps.
    launcher:ClearAllPoints()
    launcher:SetPoint("CENTER", Minimap, "CENTER",
        x * (math.max(1, Minimap:GetWidth()) / 2 + 10),
        y * (math.max(1, Minimap:GetHeight()) / 2 + 10))
end
function api.ResetUI()
    if not panel or not launcher then return end
    LaTaverneSettings.angle = 220
    position()
    panel:ClearAllPoints(); panel:SetPoint("CENTER"); panel:Show(); updateStatus()
end
local function initialize()
    if launcher then return end
    if type(LaTaverneSettings) ~= "table" then LaTaverneSettings = {} end
    local angle = tonumber(LaTaverneSettings.angle)
    LaTaverneSettings.angle = angle and angle == angle and math.abs(angle) < 10000 and angle or 220

    panel = CreateFrame("Frame", "LaTavernePanel", UIParent, "BasicFrameTemplateWithInset")
    panel:SetSize(460, 480)
    panel:SetPoint("CENTER")
    panel:SetClampedToScreen(true)
    panel:SetMovable(true)
    panel:EnableMouse(true)
    panel:RegisterForDrag("LeftButton")
    panel:SetScript("OnDragStart", panel.StartMoving)
    panel:SetScript("OnDragStop", panel.StopMovingOrSizing)
    panel.TitleText:SetText("La Taverne")
    tinsert(UISpecialFrames, "LaTavernePanel")
    status = panel:CreateFontString(nil, "OVERLAY", "GameFontHighlight")
    status:SetPoint("TOPLEFT", 22, -48)
    status:SetWidth(416)
    status:SetJustifyH("LEFT")
    exportButton = CreateFrame("Button", nil, panel, "UIPanelButtonTemplate")
    exportButton:SetSize(250, 30)
    exportButton:SetPoint("BOTTOM", 0, 113)
    exportButton:SetText("Actualiser pour La Taverne")
    exportButton:SetScript("OnClick", function() api.Export() end)
    local journal = CreateFrame("Button", nil, panel, "UIPanelButtonTemplate")
    journalButton = journal
    journal:SetSize(250, 28)
    journal:SetPoint("BOTTOM", 0, 78)
    journal:SetText("Ouvrir Dungeon Journal")
    journal:SetEnabled(type(SlashCmdList.FOREVERDUNGEONJOURNAL) == "function")
    journal:SetScript("OnClick", function()
        if type(SlashCmdList.FOREVERDUNGEONJOURNAL) == "function" then
            SlashCmdList.FOREVERDUNGEONJOURNAL("")
        end
    end)
    local help = panel:CreateFontString(nil, "OVERLAY", "GameFontHighlightSmall")
    help:SetPoint("BOTTOM", 0, 18)
    help:SetWidth(386)
    help:SetText("Actualiser recharge l’interface et enregistre les données.\nL’addon ne peut pas confirmer leur lecture par l’application.\n\nAucun envoi sur Internet. /taverne reset replace ce panneau.\nSources lues si installées : ForeverDungeonJournal, Auctionator.")
    panel:Hide()

    launcher = CreateFrame("Button", "LaTaverneMinimapButton", Minimap)
    launcher:SetSize(32, 32)
    launcher:SetFrameStrata("MEDIUM")
    launcher:SetFrameLevel(Minimap:GetFrameLevel() + 8)
    launcher:RegisterForClicks("LeftButtonUp")
    launcher:RegisterForDrag("LeftButton")
    local icon = launcher:CreateTexture(nil, "BACKGROUND")
    icon:SetTexture("Interface\\Icons\\INV_Drink_03")
    icon:SetSize(21, 21)
    icon:SetPoint("CENTER")
    icon:SetTexCoord(0.08, 0.92, 0.08, 0.92)
    local border = launcher:CreateTexture(nil, "OVERLAY")
    border:SetTexture("Interface\\Minimap\\MiniMap-TrackingBorder")
    border:SetSize(54, 54)
    border:SetPoint("TOPLEFT")
    launcher:SetHighlightTexture("Interface\\Minimap\\UI-Minimap-ZoomButton-Highlight")
    launcher:SetScript("OnClick", function()
        if not dragging and clock() >= ignoreClickUntil then api.Toggle() end
    end)
    launcher:SetScript("OnEnter", function(self)
        GameTooltip:SetOwner(self, "ANCHOR_LEFT")
        GameTooltip:AddLine("La Taverne", 0.85, 0.70, 0.40)
        GameTooltip:AddLine("Clic : ouvrir le panneau", 1, 1, 1)
        GameTooltip:AddLine("Glisser : déplacer autour de la mini-carte", 1, 1, 1)
        GameTooltip:Show()
    end)
    launcher:SetScript("OnLeave", function() GameTooltip:Hide() end)
    launcher:SetScript("OnDragStart", function(self)
        dragging = true
        GameTooltip:Hide()
        self:SetScript("OnUpdate", function()
            local x, y = GetCursorPosition()
            local cx, cy = Minimap:GetCenter()
            local scale = Minimap:GetEffectiveScale()
            if not cx or not cy or not scale or scale <= 0 then return end
            LaTaverneSettings.angle = math.deg(math.atan2(
                (y / scale - cy) / (math.max(1, Minimap:GetHeight()) / 2 + 10),
                (x / scale - cx) / (math.max(1, Minimap:GetWidth()) / 2 + 10)))
            position()
        end)
    end)
    local function stopDrag(self)
        self:SetScript("OnUpdate", nil)
        if dragging then ignoreClickUntil = clock() + 0.2 end
        dragging = false
    end
    launcher:SetScript("OnDragStop", stopDrag)
    launcher:SetScript("OnHide", stopDrag)
    if Minimap.HookScript then Minimap:HookScript("OnSizeChanged", position) end
    position()
    local elapsed = 0
    panel:SetScript("OnUpdate", function(_, dt)
        elapsed = elapsed + dt
        if elapsed >= 1 then elapsed = 0; updateStatus() end
    end)
end
local events = CreateFrame("Frame")
events:RegisterEvent("PLAYER_LOGIN")
events:SetScript("OnEvent", initialize)
