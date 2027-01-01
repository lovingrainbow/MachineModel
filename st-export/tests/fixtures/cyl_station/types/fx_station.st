FUNCTION_BLOCK fx_station
VAR_IN_OUT
    ctrl : ST_fx_station;
    cyl : ST_fx_cylinder;
END_VAR
VAR
    step : INT;          // 0 待機、10 伸出中、20 縮回中、30 原點復歸中
END_VAR

ctrl.error_fault := cyl.error_ext OR cyl.error_ret;
ctrl.at_home := cyl.at_ret;

IF ctrl.error_fault OR NOT ctrl.ena_run THEN
    step := 0;
ELSIF ctrl.cmd_home THEN
    step := 30;
ELSIF step = 30 THEN
    step := 0;
ELSIF NOT ctrl.cmd_hold THEN
    // 暫停時停在目前步序：進行中的動作做完，但不進下一步。
    IF step = 0 THEN
        IF ctrl.cmd_start AND cyl.at_ret THEN
            step := 10;
        END_IF;
    ELSIF step = 10 THEN
        IF cyl.at_ext THEN
            step := 20;
        END_IF;
    ELSIF step = 20 THEN
        IF cyl.at_ret THEN
            ctrl.count_done := ctrl.count_done + 1;
            step := 0;
        END_IF;
    END_IF;
END_IF;

cyl.cmd_ext := step = 10;
cyl.cmd_ret := step = 20 OR step = 30;
cyl.cmd_reset := ctrl.cmd_reset;
cyl.ena_ext := ctrl.ena_run OR ctrl.ena_man;
cyl.ena_ret := ctrl.ena_run OR ctrl.ena_man;
cyl.ena_man := ctrl.ena_man;
ctrl.at_running := step = 10 OR step = 20;
END_FUNCTION_BLOCK
