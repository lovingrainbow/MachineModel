FUNCTION_BLOCK fx_cylinder
VAR_INPUT
    lim_ext : BOOL;
    lim_ret : BOOL;
END_VAR
VAR_OUTPUT
    valve_ext : BOOL;
    valve_ret : BOOL;
END_VAR
VAR_IN_OUT
    ctrl : ST_fx_cylinder;
END_VAR
VAR
    req_ext : BOOL;
    req_ret : BOOL;
    tmr_ext : TON;
    tmr_ret : TON;
END_VAR

// 自動指令，或手動模式下的手動指令，且有允許條件；兩個方向同時要求時都不動作。
req_ext := (ctrl.cmd_ext OR ctrl.man_ext AND ctrl.ena_man) AND ctrl.ena_ext;
req_ret := (ctrl.cmd_ret OR ctrl.man_ret AND ctrl.ena_man) AND ctrl.ena_ret;
IF req_ext AND req_ret THEN
    req_ext := FALSE;
    req_ret := FALSE;
END_IF;

// 動作中未到位超過設定時間即鎖住警報。
tmr_ext(IN := req_ext AND NOT lim_ext AND NOT ctrl.error_ext, PT := INT_TO_TIME(ctrl.par_ext_time));
tmr_ret(IN := req_ret AND NOT lim_ret AND NOT ctrl.error_ret, PT := INT_TO_TIME(ctrl.par_ret_time));
IF tmr_ext.Q THEN
    ctrl.error_ext := TRUE;
END_IF;
IF tmr_ret.Q THEN
    ctrl.error_ret := TRUE;
END_IF;
IF ctrl.cmd_reset THEN
    ctrl.error_ext := FALSE;
    ctrl.error_ret := FALSE;
END_IF;

valve_ext := req_ext AND NOT ctrl.error_ext;
valve_ret := req_ret AND NOT ctrl.error_ret;
ctrl.at_ext := lim_ext AND NOT lim_ret;
ctrl.at_ret := lim_ret AND NOT lim_ext;
END_FUNCTION_BLOCK
