FUNCTION_BLOCK fx_machine
VAR_INPUT
    estop_ok : BOOL;
END_VAR
VAR_IN_OUT
    ctrl : ST_fx_machine;
    stn : ST_fx_station;
END_VAR

stn.ena_run := estop_ok;
stn.cmd_reset := ctrl.man_reset;
ctrl.error_estop := NOT estop_ok;
ctrl.at_running := stn.at_running;
END_FUNCTION_BLOCK
