FUNCTION_BLOCK clamp_station
VAR_IN_OUT ctrl : ST_clamp_station; cyl : ST_clamp; spare : ST_lamp; END_VAR
cyl.cmd_ext := ctrl.cmd_go;
ctrl.at_busy := cyl.at_ext;
END_FUNCTION_BLOCK
