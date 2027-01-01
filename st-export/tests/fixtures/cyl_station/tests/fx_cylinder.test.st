(* 草稿：以下預期行為由 AI 起草，尚待使用者確認，不代表已認可的規格。 *)

TEST '手動伸出需要手動模式與允許條件'
  VAR w : wrap_fx_cylinder; END_VAR
  w(man_ext := TRUE, ena_ext := FALSE, lim_ret := TRUE, par_ext_time := 1000);
  ASSERT_FALSE(w.valve_ext);
  w(ena_ext := TRUE);
  ASSERT_FALSE(w.valve_ext);
  w(ena_man := TRUE);
  ASSERT_TRUE(w.valve_ext);
  ASSERT_FALSE(w.valve_ret);
  ASSERT_TRUE(w.at_ret);
END_TEST

TEST '伸出與縮回同時要求時兩閥都不動'
  VAR w : wrap_fx_cylinder; END_VAR
  w(cmd_ext := TRUE, cmd_ret := TRUE, ena_ext := TRUE, ena_ret := TRUE, par_ext_time := 1000, par_ret_time := 1000);
  ASSERT_FALSE(w.valve_ext);
  ASSERT_FALSE(w.valve_ret);
END_TEST

TEST '到位後不逾時'
  VAR w : wrap_fx_cylinder; END_VAR
  w(cmd_ext := TRUE, ena_ext := TRUE, par_ext_time := 1000);
  ADVANCE_TIME(500000000);
  w(lim_ext := TRUE);
  ADVANCE_TIME(2000000000);
  w();
  ASSERT_TRUE(w.at_ext);
  ASSERT_TRUE(w.valve_ext);
  ASSERT_FALSE(w.error_ext);
END_TEST

TEST '伸出逾時鎖住警報並關閥，復歸後解除'
  VAR w : wrap_fx_cylinder; END_VAR
  w(cmd_ext := TRUE, ena_ext := TRUE, par_ext_time := 1000);
  ADVANCE_TIME(900000000);
  w();
  ASSERT_FALSE(w.error_ext);
  ADVANCE_TIME(200000000);
  w();
  ASSERT_TRUE(w.error_ext);
  ASSERT_FALSE(w.valve_ext);
  w(cmd_ext := FALSE);
  ASSERT_TRUE(w.error_ext);
  w(cmd_reset := TRUE);
  ASSERT_FALSE(w.error_ext);
END_TEST

TEST '縮回逾時'
  VAR w : wrap_fx_cylinder; END_VAR
  w(man_ret := TRUE, ena_man := TRUE, ena_ret := TRUE, par_ret_time := 300);
  ASSERT_TRUE(w.valve_ret);
  ADVANCE_TIME(400000000);
  w();
  ASSERT_TRUE(w.error_ret);
  ASSERT_FALSE(w.valve_ret);
  ASSERT_FALSE(w.error_ext);
END_TEST
