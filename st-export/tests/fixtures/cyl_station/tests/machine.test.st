(* 草稿：以下預期行為由 AI 起草，尚待使用者確認，不代表已認可的規格。 *)
(* 整包測試。各 Unit 的呼叫順序不屬於約定，所以輸入改變後掃描三次才斷言。 *)

TEST '整包：啟動一個完整循環'
  VAR m : machine_logic; i : INT; END_VAR
  m(plc1_X_EstopOk := TRUE, plc1_X_CylRetLs := TRUE, plc1_D_CylExtTime := 1000, plc1_D_CylRetTime := 1000);
  m(); m(); m();
  ASSERT_FALSE(m.plc1_Y_CylExt);
  ASSERT_FALSE(m.plc1_M_EstopAlarm);
  m(plc1_M_Start := TRUE);
  m(); m();
  ASSERT_TRUE(m.plc1_Y_CylExt);
  ASSERT_TRUE(m.plc1_M_StationRunning);
  ASSERT_TRUE(m.plc1_M_MachineRunning);
  m(plc1_M_Start := FALSE, plc1_X_CylRetLs := FALSE, plc1_X_CylExtLs := TRUE);
  m(); m();
  ASSERT_TRUE(m.plc1_M_CylAtExt);
  ASSERT_FALSE(m.plc1_Y_CylExt);
  ASSERT_TRUE(m.plc1_Y_CylRet);
  m(plc1_X_CylExtLs := FALSE, plc1_X_CylRetLs := TRUE);
  m(); m();
  ASSERT_FALSE(m.plc1_Y_CylRet);
  ASSERT_FALSE(m.plc1_M_StationRunning);
  ASSERT_FALSE(m.plc1_M_MachineRunning);
  ASSERT_EQ(m.plc1_D_DoneCount, 1);
END_TEST

TEST '整包：伸出逾時、站異常、復歸'
  VAR m : machine_logic; END_VAR
  m(plc1_X_EstopOk := TRUE, plc1_X_CylRetLs := TRUE, plc1_D_CylExtTime := 1000, plc1_D_CylRetTime := 1000);
  m(); m(); m();
  m(plc1_M_Start := TRUE);
  m(); m();
  m(plc1_M_Start := FALSE, plc1_X_CylRetLs := FALSE);
  ADVANCE_TIME(1500000000);
  m(); m(); m();
  ASSERT_TRUE(m.plc1_M_CylErrExt);
  ASSERT_TRUE(m.plc1_M_StationFault);
  ASSERT_FALSE(m.plc1_Y_CylExt);
  ASSERT_FALSE(m.plc1_M_StationRunning);
  m(plc1_M_Reset := TRUE);
  m(); m();
  ASSERT_FALSE(m.plc1_M_CylErrExt);
  ASSERT_FALSE(m.plc1_M_StationFault);
  ASSERT_EQ(m.plc1_D_DoneCount, 0);
END_TEST

TEST '整包：手動動作與緊急停止'
  VAR m : machine_logic; END_VAR
  m(plc1_X_EstopOk := TRUE, plc1_M_CylManExt := TRUE, plc1_D_CylExtTime := 1000, plc1_D_CylRetTime := 1000);
  m(); m(); m();
  ASSERT_TRUE(m.plc1_Y_CylExt);
  m(plc1_X_EstopOk := FALSE);
  m(); m();
  ASSERT_FALSE(m.plc1_Y_CylExt);
  ASSERT_TRUE(m.plc1_M_EstopAlarm);
END_TEST
