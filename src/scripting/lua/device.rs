use crate::device;
use crate::device::commands;

impl mlua::UserData for device::MSIDevice {
  // fn add_fields<F: mlua::UserDataFields<Self>>(fields: &mut F) {
  //   // fields.add_field_method_get("val", |_, this| Ok(this.0));
  //   fields.add_field_method_get("code", |_, this| Ok(Code));
  // }

  fn add_methods<M: mlua::UserDataMethods<Self>>(methods: &mut M) {
    // methods.add_method_mut("get_volume", |_, this, ()| -> Result<u32, mlua::Error> {
    //   let val = this
    //     .get_volume()
    //     .map_err(mlua::ExternalError::into_lua_err)?;
    //   Ok(val)
    // });

    methods.add_method_mut("get_kvm", |_, this, ()| -> Result<u32, mlua::Error> {
      let val = this.get_kvm().map_err(mlua::ExternalError::into_lua_err)?;
      Ok(val)
    });

    methods.add_method_mut("get_input", |_, this, ()| -> Result<u32, mlua::Error> {
      let val = this
        .get_input()
        .map_err(mlua::ExternalError::into_lua_err)?;
      Ok(val)
    });

    // methods.add_method_mut(
    //   "set_volume",
    //   |_, this, level: u8| -> Result<(), mlua::Error> {
    //     this
    //       .set_volume(level)
    //       .map_err(mlua::ExternalError::into_lua_err)?;
    //     Ok(())
    //   },
    // );

    methods.add_method_mut(
      "set_kvm",
      |_, this, position: u8| -> Result<(), mlua::Error> {
        this
          .set_kvm(position)
          .map_err(mlua::ExternalError::into_lua_err)?;
        Ok(())
      },
    );

    methods.add_method_mut(
      "set_input",
      |_, this, position: u8| -> Result<(), mlua::Error> {
        this
          .set_input(position)
          .map_err(mlua::ExternalError::into_lua_err)?;
        Ok(())
      },
    );

    methods.add_method_mut("get_model_id", |_, this, ()| -> Result<u32, mlua::Error> {
      this
        .get_model_id()
        .map_err(mlua::ExternalError::into_lua_err)
    });

    methods.add_method_mut(
      "get_model_name",
      |_, this, ()| -> Result<String, mlua::Error> {
        this
          .get_model_name()
          .map_err(mlua::ExternalError::into_lua_err)
      },
    );

    methods.add_method_mut(
      "get_fw_version",
      |_, this, ()| -> Result<String, mlua::Error> {
        this
          .get_fw_version()
          .map_err(mlua::ExternalError::into_lua_err)
      },
    );

    methods.add_method_mut(
      "get_uart_version",
      |_, this, ()| -> Result<u32, mlua::Error> {
        this
          .get_uart_version()
          .map_err(mlua::ExternalError::into_lua_err)
      },
    );

    methods.add_method_mut(
      "get_panel_name",
      |_, this, ()| -> Result<String, mlua::Error> {
        this
          .get_panel_name()
          .map_err(mlua::ExternalError::into_lua_err)
      },
    );

    methods.add_method_mut(
      "get",
      |lua, this, feature: String| -> Result<mlua::Value, mlua::Error> {
        match this
          .get_feature(&feature)
          .map_err(mlua::ExternalError::into_lua_err)?
        {
          commands::CommandValue::Int(v) => Ok(mlua::Value::Integer(i64::from(v))),
          commands::CommandValue::Text(s) => Ok(mlua::Value::String(lua.create_string(&s)?)),
        }
      },
    );

    methods.add_method_mut(
      "set",
      |_, this, (feature, value): (String, u32)| -> Result<(), mlua::Error> {
        this
          .set_feature(&feature, value)
          .map_err(mlua::ExternalError::into_lua_err)
      },
    );
  }
}
