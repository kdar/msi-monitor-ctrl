local ctrl = require("ctrl:v2")

local VENDOR_ID = 0x1462
local PRODUCT_ID = 0x3fa4

---@type PluginV2
local M = {}

local hotkey_id
local hotplug_id

function M.init()
  if ctrl.host.os == "macos" then
    -- On macOS, cmd and ctrl are swapped to match a Windows keyboard layout.
    hotkey_id = ctrl.events.hotkey("shift+super+alt+ArrowRight")
    -- Detect when the monitor is plugged in so we can arrange displays with `displayplacer`.
    hotplug_id = ctrl.events.hotplug()
  else
    hotkey_id = ctrl.events.hotkey("shift+control+alt+ArrowRight")
  end

  -- Autorun the program on startup with the current CLI arguments.
  ctrl.app.autorun()
end

function M.on_hotkey(ev)
  if ev.id ~= hotkey_id then
    return
  end

  local dev = ctrl.monitor.open(VENDOR_ID, PRODUCT_ID)
  -- If we are on Windows, set input to 3 ("Type-C") and KVM to 2 ("Type-C").
  -- Otherwise, set input to 2 ("DisplayPort") and KVM to 1 ("Upstream").
  if ctrl.host.os == "windows" then
    dev:set_input(3)
    dev:set_kvm(2)
  else
    dev:set_input(2)
    dev:set_kvm(1)
  end
end

function M.on_hotplug(ev)
  -- We only care about our specific monitor.
  if ev.id ~= hotplug_id or ev.vendor_id ~= VENDOR_ID or ev.product_id ~= PRODUCT_ID then
    return
  end

  -- If connected on macOS, configure the external monitor as an extension of the MacBook display.
  if ev.status == "connected" then
    print("Monitor connected")
    ctrl.process.exec("displayplacer", {
      "id:3FDCE03B-E3E4-24D1-82FE-C00ABF19A2B0 res:2560x1440 hz:59 color_depth:8 enabled:true scaling:off origin:(0,0) degree:0",
      "id:3145D954-9166-4630-537F-6A7A36E2B478 res:1792x1120 hz:59 color_depth:4 enabled:true scaling:on origin:(2560,0) degree:0",
    })
  else
    -- If disconnected, mirror the display so macOS treats it as a single display.
    print("Monitor disconnected")
    ctrl.process.exec("displayplacer", {
      "id:3145D954-9166-4630-537F-6A7A36E2B478+3FDCE03B-E3E4-24D1-82FE-C00ABF19A2B0 res:1792x1120 hz:59 color_depth:8 enabled:true scaling:on origin:(0,0) degree:0",
    })
  end
end

return M
