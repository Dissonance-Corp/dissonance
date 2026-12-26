-- Dissonance: tells the Dissonance desktop app which character you are playing.
--
-- Fully automatic: there is nothing to type or configure. It only READS what the game
-- shows every player (name, race, class, level, zone) and keeps it in DissonanceDB, a
-- SavedVariables file that the desktop app reads from disk. Nothing is sent from here
-- and nothing is changed in the game (no chat logging, no settings).
--
-- The game writes SavedVariables when you log out or /reload, so the file always holds
-- the last character and place you were seen.

local ADDON_VERSION = 1

DissonanceDB = DissonanceDB or {}
DissonanceDB.live = nil -- left over from an early test version

-- What the game knows about my character right now, or nil while it is still loading.
local function snapshot(levelOverride)
  local name = UnitName("player")
  if not name or name == "" or name == UNKNOWNOBJECT then return nil end

  local raceName, raceFile = UnitRace("player")
  local className, classFile = UnitClass("player")
  local zone = GetRealZoneText and GetRealZoneText() or ""
  if not zone or zone == "" then zone = GetZoneText() or "" end

  return {
    v = ADDON_VERSION,
    name = name,
    realm = GetRealmName() or "",
    race = raceName or "",
    raceFile = raceFile or "",
    class = className or "",
    classFile = classFile or "",
    level = levelOverride or UnitLevel("player") or 0,
    faction = UnitFactionGroup("player") or "",
    zone = zone,
    subzone = GetSubZoneText() or "",
    at = time(),
  }
end

local function update(levelOverride)
  local s = snapshot(levelOverride)
  if not s then return end

  local key = s.name .. "-" .. s.realm
  DissonanceDB.characters = DissonanceDB.characters or {}

  -- Keep the last known zone while the game is between maps (it reports an empty name).
  local previous = DissonanceDB.characters[key]
  if s.zone == "" and previous then
    s.zone = previous.zone or ""
    s.subzone = previous.subzone or ""
  end

  DissonanceDB.characters[key] = s
  DissonanceDB.last = key
end

local frame = CreateFrame("Frame")
frame:SetScript("OnEvent", function(_, event, ...)
  if event == "PLAYER_LEVEL_UP" then
    update((...))
  else
    update()
  end
end)

-- An event this game version does not have must not break the others.
for _, event in ipairs({
  "PLAYER_LOGIN",
  "PLAYER_ENTERING_WORLD",
  "ZONE_CHANGED_NEW_AREA",
  "ZONE_CHANGED",
  "ZONE_CHANGED_INDOORS",
  "PLAYER_LEVEL_UP",
  "PLAYER_LOGOUT",
}) do
  pcall(frame.RegisterEvent, frame, event)
end
