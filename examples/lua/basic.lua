local ctrl = require("ctrl:v2")

-- Omit arguments to open the first detected monitor, or pass (vendor_id, product_id).
local dev = ctrl.monitor.open()
local info = dev:info()
print("Switching " .. (info.model_name or "monitor") .. " (FW " .. (info.fw_version or "?") .. ")")

-- Must set the input before we switch KVM. If we switch the KVM first, we
-- will lose USB access to the monitor.
dev:set_input(3)
dev:set_kvm(2)
