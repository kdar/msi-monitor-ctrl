---@meta

---@type string
_G.host_os = ""

---@type string
_G.host_arch = ""

---@type string
_G.host_family = ""

---@param duration integer
---@return nil
function sleep_ms(duration) end

--- Run a program synchronously and return its process exit status.
---@param program string
---@param args? string[]
---@return integer
function execute(program, args) end

--- Stop the current script. In headless mode this becomes the process exit code.
---@param code? integer Defaults to 0.
function exit(code) end

---@param hotkey string
---@param callback function   
---@return nil
function register_hotkey(hotkey, callback) end

---Register a global mouse binding such as "ctrl+shift+MouseBack".
---Use MouseLeft, MouseMiddle, MouseRight, MouseBack, or MouseForward after any modifiers.
---The callback runs on release and matches the modifiers held at press time.
---@param hotkey string
---@param callback fun(binding: string)
function register_mouse_hotkey(hotkey, callback) end

---@param callback function
---@return nil
function register_hotplug(hotkey, callback) end

---@param callback fun(edge: "n"|"s"|"w"|"e"|"ne"|"nw"|"se"|"sw"): nil
---@return nil
---Register a callback fired when the mouse enters a screen edge or corner.
---The callback receives one of "n", "s", "w", "e", "ne", "nw", "se", "sw"
---and fires once per zone entry — it does not repeat while the mouse stays
---in the same zone.
function register_screen_edge(callback) end

---@return nil
function main_loop() end

---@param title string
---@param message string
---@param level string
---@param buttoncfg table
---@return nil
function msgbox(title, message, level, buttoncfg) end

---@param app_path string? Optional app path to run. If not provided, will use what the command was run with.
---@param args string[]? Optional args to use. If not provided, will use what the command was run with.
---@return nil
function autorun(cmd, app_path, args) end

---@param x number Absolute or relative x position.
---@param y number Absolute or relative y position.
---@param moving_time number Floating number for how long to take moving the mouse.
---@param mode string "rel" or "abs" to move relatively or absolutely.
---@return nil
function move_mouse(x, y, moving_time, mode) end

---@return number ... Width and height
function screen_size() end

---@param key_str string The key to press (e.g., "return", "a", "shift", "f1"). For single characters, just pass the character.
---@param direction string "click", "press", or "release" (or "c", "p", "r").
---@return nil
function key(key_str, direction) end

---@param lo_interval number Low interval time in milliseconds.
---@param hi_interval number High interval time in milliseconds.
---@param callback function   
---@return number id An ID you can use to call unregister_interval.
---Register an interval on which to execute a function. A random
---number will be chosen between lo_interval and hi_interval. If
---they are equal values, it will always use that value to execute
---the function.
function register_interval(lo_interval, hi_interval, callback) end

---@param id number The ID returned from register_interval. 
---@return nil
function unregister_interval(id) end

---@class Device
local Device = {}

---@param vendor_id integer
---@param product_id integer
---@return Device
function device_open(vendor_id, product_id) end

---@param vendor_id integer
---@param product_id integer
---@return boolean
function device_is_connected(vendor_id, product_id) end

---@class DiscoveredMonitor
---@field vendor_id integer
---@field product_id integer
---@field product_name string?
---@field manufacturer string?
---@field model_id integer?
---@field model_name string?
---@field fw_version string?
---@field uart_version integer?
---@field panel_name string?
---@field current_input integer?
---@field current_input_label string?
---@field current_kvm integer?
---@field current_kvm_label string?
---@field supported boolean
---@field supports_kvm boolean

---Discover and probe all connected MSI monitors.
---@return DiscoveredMonitor[]
function device_discover() end

---@param self self
---@return integer
function Device:get_kvm() end

---@param self self
---@param position integer
---@return nil
function Device:set_kvm(position) end

---@param self self
---@return integer
function Device:get_input() end

---@param self self
---@param position integer
---@return nil
function Device:set_input(position) end

---@param self self
---@return integer
function Device:get_model_id() end

---@param self self
---@return string
function Device:get_model_name() end

---@param self self
---@return string
function Device:get_fw_version() end

---@param self self
---@return integer
function Device:get_uart_version() end

---@class MonitorCommandInfo
---@field name string
---@field label string
---@field category string
---@field readable boolean
---@field writable boolean

---List all MSI monitor UART commands supported by the command table.
---@return MonitorCommandInfo[]
function device_commands() end

---@param self self
---@return string
function Device:get_panel_name() end

---Read any monitor feature by command name (e.g. "brightness", "display_hdr", "type_cpd_charge", "pixel_shift").
---@param self self
---@param feature string
---@return integer|string
function Device:get(feature) end

---Write any monitor feature by command name (e.g. dev:set("brightness", 80)).
---@param self self
---@param feature string
---@param value integer
---@return nil
function Device:set(feature, value) end
