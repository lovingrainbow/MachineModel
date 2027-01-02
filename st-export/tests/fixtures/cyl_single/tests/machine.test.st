(* 草稿：四種單動氣缸整包機台行為測試（尚待使用者確認）。 *)
(* 各 Unit 的呼叫順序不屬於約定，所以輸入改變後掃描三次才斷言。 *)

TEST '整包：初始化不切換閥，循環停止做完一個循環'
  VAR m : machine_logic; END_VAR
  m(
    plc1_X_EstopOk := TRUE,
    plc1_X_Cyl2OffLs := TRUE,
    plc1_X_CylOffLs := TRUE,
    plc1_D_Cyl2OnTime := 1000,
    plc1_D_Cyl2OffTime := 1000,
    plc1_D_CylOnOnTime := 1000,
    plc1_D_CylOnOffTime := 500,
    plc1_D_CylOffOnTime := 500,
    plc1_D_CylOffOffTime := 1000,
    plc1_D_Cyl0OnTime := 500,
    plc1_D_Cyl0OffTime := 500
  );
  m(); m(); m();
  ASSERT_FALSE(m.plc1_Y_Cyl2Valve);
  ASSERT_FALSE(m.plc1_Y_CylOnValve);
  ASSERT_FALSE(m.plc1_Y_CylOffValve);
  ASSERT_FALSE(m.plc1_Y_Cyl0Valve);
  m(plc1_M_Reset := TRUE);
  m(); m(); m();
  m(plc1_M_Reset := FALSE);
  ADVANCE_TIME(600000000);
  m(); m(); m();
  ASSERT_TRUE(m.plc1_M_StationAtHome);
  ASSERT_FALSE(m.plc1_Y_Cyl2Valve);
  m(plc1_M_Start := TRUE);
  m(); m();
  ASSERT_TRUE(m.plc1_Y_Cyl2Valve);
  ASSERT_TRUE(m.plc1_Y_CylOnValve);
  ASSERT_TRUE(m.plc1_Y_CylOffValve);
  ASSERT_TRUE(m.plc1_Y_Cyl0Valve);
  m(plc1_M_Start := FALSE, plc1_M_CycleStop := TRUE, plc1_X_Cyl2OffLs := FALSE, plc1_X_CylOffLs := FALSE);
  ADVANCE_TIME(600000000);
  m(plc1_X_Cyl2OnLs := TRUE, plc1_X_CylOnLs := TRUE);
  m(); m(); m();
  ASSERT_FALSE(m.plc1_Y_Cyl2Valve);
  ASSERT_FALSE(m.plc1_Y_CylOnValve);
  ASSERT_FALSE(m.plc1_Y_CylOffValve);
  ASSERT_FALSE(m.plc1_Y_Cyl0Valve);
  m(plc1_M_CycleStop := FALSE, plc1_X_Cyl2OnLs := FALSE, plc1_X_CylOnLs := FALSE);
  ADVANCE_TIME(600000000);
  m(plc1_X_Cyl2OffLs := TRUE, plc1_X_CylOffLs := TRUE);
  m(); m(); m();
  ASSERT_TRUE(m.plc1_M_StationAtHome);
  ASSERT_FALSE(m.plc1_M_StationRunning);
  ASSERT_EQ(m.plc1_D_DoneCount, 1);
END_TEST

TEST '整包：動作中立即停止不關閥，做到位後停且不續跑'
  VAR m : machine_logic; END_VAR
  m(
    plc1_X_EstopOk := TRUE,
    plc1_X_Cyl2OffLs := TRUE,
    plc1_X_CylOffLs := TRUE,
    plc1_D_Cyl2OnTime := 1000,
    plc1_D_Cyl2OffTime := 1000,
    plc1_D_CylOnOnTime := 1000,
    plc1_D_CylOnOffTime := 500,
    plc1_D_CylOffOnTime := 500,
    plc1_D_CylOffOffTime := 1000,
    plc1_D_Cyl0OnTime := 500,
    plc1_D_Cyl0OffTime := 500
  );
  m(); m(); m();
  m(plc1_M_Reset := TRUE);
  m(); m(); m();
  m(plc1_M_Reset := FALSE);
  ADVANCE_TIME(600000000);
  m(); m(); m();
  m(plc1_M_Start := TRUE);
  m(); m();
  m(plc1_M_Start := FALSE, plc1_X_Cyl2OffLs := FALSE, plc1_X_CylOffLs := FALSE);
  ADVANCE_TIME(200000000);
  m(plc1_M_Stop := TRUE);
  m(); m();
  ASSERT_EQ(m.plc1_D_State, 0);
  ASSERT_FALSE(m.plc1_M_StationRunning);
  ASSERT_TRUE(m.plc1_Y_Cyl2Valve);
  ASSERT_TRUE(m.plc1_Y_CylOnValve);
  ASSERT_TRUE(m.plc1_Y_CylOffValve);
  ASSERT_TRUE(m.plc1_Y_Cyl0Valve);
  m(plc1_M_Stop := FALSE);
  ADVANCE_TIME(400000000);
  m(plc1_X_Cyl2OnLs := TRUE, plc1_X_CylOnLs := TRUE);
  m(); m(); m();
  ASSERT_TRUE(m.plc1_M_Cyl2AtOn);
  ASSERT_TRUE(m.plc1_M_CylOnAtOn);
  ASSERT_TRUE(m.plc1_M_CylOffAtOn);
  ASSERT_TRUE(m.plc1_M_Cyl0AtOn);
  ASSERT_EQ(m.plc1_D_DoneCount, 0);
  ASSERT_EQ(m.plc1_D_State, 0);
  ASSERT_TRUE(m.plc1_Y_Cyl2Valve);
END_TEST

TEST '整包：手動按一下保持、通訊中斷保持、逾時與復歸不切換閥'
  VAR m : machine_logic; END_VAR
  m(
    plc1_X_EstopOk := TRUE,
    plc1_X_Cyl2OffLs := TRUE,
    plc1_X_CylOffLs := TRUE,
    plc1_D_Cyl2OnTime := 500,
    plc1_D_Cyl2OffTime := 500,
    plc1_D_CylOnOnTime := 500,
    plc1_D_CylOnOffTime := 500,
    plc1_D_CylOffOnTime := 500,
    plc1_D_CylOffOffTime := 500,
    plc1_D_Cyl0OnTime := 500,
    plc1_D_Cyl0OffTime := 500
  );
  m(); m(); m();
  m(plc1_M_Reset := TRUE);
  m(); m(); m();
  m(plc1_M_Reset := FALSE);
  ADVANCE_TIME(600000000);
  m(); m(); m();
  m(plc1_M_Manual := TRUE, plc1_M_Heartbeat := TRUE);
  m(); m(); m();
  m(plc1_M_Cyl2ManOn := TRUE);
  m(); m();
  m(plc1_M_Cyl2ManOn := FALSE, plc1_X_Cyl2OffLs := FALSE);
  m(); m();
  ASSERT_TRUE(m.plc1_Y_Cyl2Valve);
  ADVANCE_TIME(2500000000);
  m(); m(); m();
  ASSERT_FALSE(m.plc1_M_CommOk);
  ASSERT_TRUE(m.plc1_Y_Cyl2Valve);
  ASSERT_TRUE(m.plc1_M_Cyl2ErrOn);
  m(plc1_M_Manual := FALSE, plc1_M_Reset := TRUE);
  m(); m(); m();
  ASSERT_FALSE(m.plc1_M_Cyl2ErrOn);
  ASSERT_TRUE(m.plc1_Y_Cyl2Valve);
END_TEST
