stn.ena_run := estop_ok;
stn.cmd_reset := ctrl.man_reset;
ctrl.error_estop := NOT estop_ok;
ctrl.at_running := stn.at_running;
