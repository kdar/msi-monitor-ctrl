local ctrl = require("ctrl:v2")

---@type PluginV2
local M = {}

local hotkey_id
-- local mouse_id

local function switch_monitor()
  local dev = ctrl.monitor.open()
  dev:set_input(3)
  dev:set_kvm(2)
end

function M.init()
  hotkey_id = ctrl.events.hotkey("shift+control+alt+ArrowRight")
  -- To also switch from a mouse side button, uncomment this line:
  -- mouse_id = ctrl.events.mouse_hotkey("ctrl+shift+MouseBack")
end

function M.on_hotkey(ev)
  if ev.id == hotkey_id then
    switch_monitor()
    -- Unregister later if needed:
    -- ctrl.events.cancel(hotkey_id)
  end
end

-- function M.on_mouse_hotkey(ev)
--   if ev.id == mouse_id then
--     switch_monitor()
--   end
-- end

return M
