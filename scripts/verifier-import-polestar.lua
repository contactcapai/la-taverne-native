-- Checks a Polestar import string with Polestar's own code (Core/Guides.lua + Core/Import.lua
-- of the installed addon, read-only), outside the game. Only what needs the game client is
-- stood in for: the client's base64/zlib decoder (the payload, decoded beforehand, is given
-- as a file), events, settings and the saved store.
-- Usage : lua scripts/verifier-import-polestar.lua <dossier Polestar> <chaîne.txt> <charge.json>
local polestar, stringFile, payloadFile = ...
assert(polestar and stringFile and payloadFile, "usage : lua verifier-import-polestar.lua <dossier Polestar> <chaîne.txt> <charge.json>")
local function read(path)
    local f = assert(io.open(path, "rb"))
    local s = f:read("a")
    f:close()
    return s
end
local text, payload = read(stringFile), read(payloadFile)

-- Anything Polestar asks the game or its other files for: a callable, indexable stand-in.
local stub
stub = setmetatable({}, {
    __index = function() return stub end,
    __call = function() return nil end,
    __concat = function(a, b) return tostring(a == stub and "" or a) .. tostring(b == stub and "" or b) end,
})
local ns = setmetatable({
    L = setmetatable({}, { __index = function(_, k) return k end }),
    DB = function() return {} end,
    Debug = function() end,
    EscapeText = function(s) return s end,
}, { __index = function() return stub end })
_G.C_EncodingUtil = {
    DecodeBase64 = function(s) return s end,
    DecompressString = function() return payload end,
}
_G.Enum = { CompressionMethod = { Zlib = 1 } }
setmetatable(_G, { __index = function() return stub end })

for _, file in ipairs({ "Core/Guides.lua", "Core/Import.lua" }) do
    local chunk = assert(loadfile(polestar .. "/" .. file))
    local ok, err = pcall(chunk, "Polestar", ns)
    if not ok then error(file .. " : " .. tostring(err)) end
end
assert(rawget(ns, "Import"), "Import.lua n'a pas défini ns.Import")
-- The real registry checks, not a stand-in.
assert(type(rawget(ns, "Guides")) == "table" and type(ns.Guides.Validate) == "function" and type(ns.Guides.OwnsId) == "function",
    "Guides.lua n'a pas défini ses contrôles")
local entry, reason = ns.Import.Decode(text)
if not entry then
    print("REFUSÉ : " .. tostring(reason))
    os.exit(1)
end
print(("ACCEPTÉ par Polestar : %s, %d étapes, format %s, licence %s"):format(entry.guide.id, #entry.guide.steps, entry.format, entry.license))
-- Counter-check: the same code refuses a damaged string.
local damaged = text:gsub("^(!PS1!)%x", "%1" .. (text:sub(6, 6) == "0" and "1" or "0"))
local refused, why = ns.Import.Decode(damaged)
print(refused and "ANOMALIE : chaîne abîmée acceptée" or ("Chaîne abîmée refusée : " .. tostring(why)))
