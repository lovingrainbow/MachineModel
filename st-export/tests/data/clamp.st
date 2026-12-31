FUNCTION_BLOCK clamp
VAR_INPUT  lim_ext : BOOL; lim_ret : BOOL; END_VAR
VAR_OUTPUT valve_ext : BOOL; END_VAR
VAR_IN_OUT ctrl : ST_clamp; END_VAR
valve_ext := (ctrl.cmd_ext OR ctrl.man_ext) AND NOT lim_ret;
ctrl.at_ext := lim_ext;
ctrl.msg_note := 'ok';
END_FUNCTION_BLOCK
