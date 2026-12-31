ctrl.error_fault := cyl.error_ext OR cyl.error_ret;

IF ctrl.man_stop OR ctrl.error_fault OR NOT ctrl.ena_run THEN
    step := 0;
ELSIF step = 0 THEN
    // 啟動取上升緣，氣缸須在縮回端。
    IF ctrl.man_start AND NOT start_prev AND cyl.at_ret THEN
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
start_prev := ctrl.man_start;

cyl.cmd_ext := step = 10;
cyl.cmd_ret := step = 20;
cyl.cmd_reset := ctrl.cmd_reset;
cyl.ena_ext := ctrl.ena_run;
cyl.ena_ret := ctrl.ena_run;
ctrl.at_running := step <> 0;
