FUNCTION_BLOCK fx_single_station
VAR_IN_OUT
    ctrl : ST_fx_single_station;
    cyl_2lim : ST_cylinder_single_2lim;
    cyl_on : ST_cylinder_single_lim_on;
    cyl_off : ST_cylinder_single_lim_off;
    cyl_0lim : ST_cylinder_single_0lim;
END_VAR
VAR
    step : INT;          // 0 待機、10 ON 端動作中、20 OFF 端動作中、30 原點復歸中
    all_on : BOOL;
    all_off : BOOL;
END_VAR

ctrl.error_fault := cyl_2lim.error_on OR cyl_2lim.error_off OR cyl_on.error_on OR cyl_off.error_off;
all_on := cyl_2lim.at_on AND cyl_on.at_on AND cyl_off.at_on AND cyl_0lim.at_on;
all_off := cyl_2lim.at_off AND cyl_on.at_off AND cyl_off.at_off AND cyl_0lim.at_off;
ctrl.at_home := all_off;

IF ctrl.error_fault OR NOT ctrl.ena_run THEN
    step := 0;
ELSIF ctrl.cmd_home THEN
    step := 30;
ELSIF step = 30 THEN
    step := 0;
ELSIF NOT ctrl.cmd_hold THEN
    IF step = 0 THEN
        IF ctrl.cmd_start AND all_off THEN
            step := 10;
        END_IF;
    ELSIF step = 10 THEN
        IF all_on THEN
            step := 20;
        END_IF;
    ELSIF step = 20 THEN
        IF all_off THEN
            ctrl.count_done := ctrl.count_done + 1;
            step := 0;
        END_IF;
    END_IF;
END_IF;

cyl_2lim.cmd_on := step = 10;
cyl_2lim.cmd_off := step = 20 OR step = 30;
cyl_2lim.cmd_reset := ctrl.cmd_reset;
cyl_2lim.ena_on := ctrl.ena_run OR ctrl.ena_man;
cyl_2lim.ena_off := ctrl.ena_run OR ctrl.ena_man;
cyl_2lim.ena_man := ctrl.ena_man;

cyl_on.cmd_on := step = 10;
cyl_on.cmd_off := step = 20 OR step = 30;
cyl_on.cmd_reset := ctrl.cmd_reset;
cyl_on.ena_on := ctrl.ena_run OR ctrl.ena_man;
cyl_on.ena_off := ctrl.ena_run OR ctrl.ena_man;
cyl_on.ena_man := ctrl.ena_man;

cyl_off.cmd_on := step = 10;
cyl_off.cmd_off := step = 20 OR step = 30;
cyl_off.cmd_reset := ctrl.cmd_reset;
cyl_off.ena_on := ctrl.ena_run OR ctrl.ena_man;
cyl_off.ena_off := ctrl.ena_run OR ctrl.ena_man;
cyl_off.ena_man := ctrl.ena_man;

cyl_0lim.cmd_on := step = 10;
cyl_0lim.cmd_off := step = 20 OR step = 30;
cyl_0lim.ena_on := ctrl.ena_run OR ctrl.ena_man;
cyl_0lim.ena_off := ctrl.ena_run OR ctrl.ena_man;
cyl_0lim.ena_man := ctrl.ena_man;

ctrl.at_running := step = 10 OR step = 20;
END_FUNCTION_BLOCK
