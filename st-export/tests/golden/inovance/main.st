(*
由 machinemodel export-st 產生（MAIN 本體）。
來源指紋：461064255fbec34e
類型版本：fx_cylinder 1、fx_machine 1、fx_station 1
實機驗證：未做（未經實機驗證）
*)
ctl_machine.man_cycle_stop := plc1_M_CycleStop;
ctl_machine.man_heartbeat := plc1_M_Heartbeat;
ctl_machine.man_home := plc1_M_Home;
ctl_machine.man_manual := plc1_M_Manual;
ctl_machine.man_pause := plc1_M_Pause;
ctl_machine.man_reset := plc1_M_Reset;
ctl_machine.man_start := plc1_M_Start;
ctl_machine.man_stop := plc1_M_Stop;
ctl_cyl1.man_ext := plc1_M_CylManExt;
ctl_cyl1.man_ret := plc1_M_CylManRet;
ctl_cyl1.par_ext_time := plc1_D_CylExtTime;
ctl_cyl1.par_ret_time := plc1_D_CylRetTime;
fb_machine(estop_ok := plc1_X_EstopOk, ctrl := ctl_machine, stn := ctl_st1);
fb_st1(ctrl := ctl_st1, cyl := ctl_cyl1);
fb_cyl1(lim_ext := plc1_X_CylExtLs, lim_ret := plc1_X_CylRetLs, ctrl := ctl_cyl1, valve_ext => plc1_Y_CylExt, valve_ret => plc1_Y_CylRet);
plc1_M_CommOk := ctl_machine.at_comm_ok;
plc1_M_MachineRunning := ctl_machine.at_running;
plc1_D_State := ctl_machine.at_state;
plc1_M_CycleStopping := ctl_machine.at_stopping;
plc1_M_EstopAlarm := ctl_machine.error_estop;
plc1_M_StationAtHome := ctl_st1.at_home;
plc1_M_StationRunning := ctl_st1.at_running;
plc1_D_DoneCount := ctl_st1.count_done;
plc1_M_StationFault := ctl_st1.error_fault;
plc1_M_CylAtExt := ctl_cyl1.at_ext;
plc1_M_CylErrExt := ctl_cyl1.error_ext;
plc1_M_CylErrRet := ctl_cyl1.error_ret;
