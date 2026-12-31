(*
  由 machinemodel export-st 產生，請勿手改。
  來源指紋：f40bfe6f00ded912
  類型版本：cell_root 3、clamp 2、clamp_station 1
  行為驗證：未執行
  實機驗證：未做
*)

TYPE
  ST_cell_root : STRUCT
    at_running : BOOL;
    man_start : BOOL;
  END_STRUCT;
  ST_clamp : STRUCT
    at_ext : BOOL;
    cmd_ext : BOOL;
    man_ext : BOOL;
    msg_note : STRING;
    par_time : INT := 3000;
  END_STRUCT;
  ST_clamp_station : STRUCT
    at_busy : BOOL;
    cmd_go : BOOL;
  END_STRUCT;
  ST_lamp : STRUCT
    at_on : BOOL;
  END_STRUCT;
END_TYPE

FUNCTION_BLOCK cell_root
VAR_IN_OUT ctrl : ST_cell_root; stn : ST_clamp_station; END_VAR
stn.cmd_go := ctrl.man_start;
ctrl.at_running := stn.at_busy;
END_FUNCTION_BLOCK

FUNCTION_BLOCK clamp
VAR_INPUT  lim_ext : BOOL; lim_ret : BOOL; END_VAR
VAR_OUTPUT valve_ext : BOOL; END_VAR
VAR_IN_OUT ctrl : ST_clamp; END_VAR
valve_ext := (ctrl.cmd_ext OR ctrl.man_ext) AND NOT lim_ret;
ctrl.at_ext := lim_ext;
ctrl.msg_note := 'ok';
END_FUNCTION_BLOCK

FUNCTION_BLOCK clamp_station
VAR_IN_OUT ctrl : ST_clamp_station; cyl : ST_clamp; spare : ST_lamp; END_VAR
cyl.cmd_ext := ctrl.cmd_go;
ctrl.at_busy := cyl.at_ext;
END_FUNCTION_BLOCK

FUNCTION_BLOCK machine_logic
VAR_INPUT
  plc1_X_Ext : BOOL;
  plc1_M_Start : BOOL;
  plc1_M_Man : BOOL;
  plc1_D_Time : INT;
END_VAR
VAR_OUTPUT
  plc1_Y_Ext : BOOL;
  plc1_M_AtExt : BOOL;
  plc1_M_Running : BOOL;
  plc1_D_Note : STRING;
END_VAR
VAR
  fb_machine : cell_root;
  fb_st1 : clamp_station;
  fb_cyl1 : clamp;
  ctl_machine : ST_cell_root;
  ctl_st1 : ST_clamp_station;
  nc_st1_spare : ST_lamp;
  ctl_cyl1 : ST_clamp;
END_VAR
ctl_machine.man_start := plc1_M_Start;
ctl_cyl1.man_ext := plc1_M_Man;
ctl_cyl1.par_time := plc1_D_Time;
fb_machine(ctrl := ctl_machine, stn := ctl_st1);
fb_st1(ctrl := ctl_st1, cyl := ctl_cyl1, spare := nc_st1_spare);
fb_cyl1(lim_ext := plc1_X_Ext, ctrl := ctl_cyl1, valve_ext => plc1_Y_Ext);
plc1_M_Running := ctl_machine.at_running;
plc1_M_AtExt := ctl_cyl1.at_ext;
plc1_D_Note := ctl_cyl1.msg_note;
END_FUNCTION_BLOCK

PROGRAM MAIN
VAR_EXTERNAL
  plc1_X_Ext : BOOL;
  plc1_Y_Ext : BOOL;
  plc1_M_Start : BOOL;
  plc1_M_Man : BOOL;
  plc1_M_AtExt : BOOL;
  plc1_M_Running : BOOL;
  plc1_D_Time : INT;
  plc1_D_Note : STRING;
END_VAR
VAR
  logic : machine_logic;
END_VAR
logic(plc1_X_Ext := plc1_X_Ext, plc1_Y_Ext => plc1_Y_Ext, plc1_M_Start := plc1_M_Start, plc1_M_Man := plc1_M_Man, plc1_M_AtExt => plc1_M_AtExt, plc1_M_Running => plc1_M_Running, plc1_D_Time := plc1_D_Time, plc1_D_Note => plc1_D_Note);
END_PROGRAM

CONFIGURATION config0
  VAR_GLOBAL
    plc1_X_Ext : BOOL;
    plc1_Y_Ext : BOOL;
    plc1_M_Start : BOOL;
    plc1_M_Man : BOOL;
    plc1_M_AtExt : BOOL;
    plc1_M_Running : BOOL;
    plc1_D_Note : STRING;
  END_VAR
  VAR_GLOBAL RETAIN
    plc1_D_Time : INT := 3000;
  END_VAR
  RESOURCE res0 ON PLC
    TASK task0(INTERVAL := T#20ms, PRIORITY := 0);
    PROGRAM instance0 WITH task0 : MAIN;
  END_RESOURCE
END_CONFIGURATION
