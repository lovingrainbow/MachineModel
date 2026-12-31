FUNCTION_BLOCK cell_root
VAR_IN_OUT ctrl : ST_cell_root; stn : ST_clamp_station; END_VAR
stn.cmd_go := ctrl.man_start;
ctrl.at_running := stn.at_busy;
END_FUNCTION_BLOCK
