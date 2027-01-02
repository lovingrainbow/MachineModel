(* 草稿：單動氣缸 cylinder_single_lim_off 行為測試（尚待使用者確認）。 *)

TEST 'lim_off：初始化不切換閥'
  VAR w : wrap_cylinder_single_lim_off; END_VAR
  w(par_on_time := 400, par_off_time := 500);
  ASSERT_FALSE(w.valve);
  ASSERT_FALSE(w.error_off);
  ADVANCE_TIME(1000000000);
  w();
  ASSERT_FALSE(w.valve);
  ASSERT_FALSE(w.error_off);
END_TEST

TEST 'lim_off：兩方向到位'
  VAR w : wrap_cylinder_single_lim_off; END_VAR
  w(lim_off := TRUE, par_on_time := 500, par_off_time := 1000);
  ASSERT_TRUE(w.at_off);
  w(cmd_on := TRUE, ena_on := TRUE, lim_off := FALSE);
  ASSERT_TRUE(w.valve);
  ADVANCE_TIME(600000000);
  w();
  ASSERT_TRUE(w.at_on);
  ASSERT_FALSE(w.at_off);
  w(cmd_on := FALSE, cmd_off := TRUE, ena_off := TRUE);
  ASSERT_FALSE(w.valve);
  ASSERT_FALSE(w.at_on);
  ADVANCE_TIME(300000000);
  w(lim_off := TRUE);
  ASSERT_TRUE(w.at_off);
  ASSERT_FALSE(w.error_off);
END_TEST

TEST 'lim_off：按一下保持與動作中立即停止與到位後停止'
  VAR w : wrap_cylinder_single_lim_off; END_VAR
  w(lim_off := TRUE, ena_man := TRUE, ena_on := TRUE, ena_off := TRUE, par_on_time := 400, par_off_time := 1000);
  w(man_on := TRUE, lim_off := FALSE);
  w(man_on := FALSE);
  ASSERT_TRUE(w.valve);
  w(ena_man := FALSE);
  ASSERT_TRUE(w.valve);
  ADVANCE_TIME(500000000);
  w();
  ASSERT_TRUE(w.at_on);
  ASSERT_TRUE(w.valve);
  w(ena_man := TRUE, man_off := TRUE);
  w(man_off := FALSE);
  ASSERT_FALSE(w.valve);
  w(lim_off := TRUE);
  ASSERT_TRUE(w.at_off);
  w(ena_man := FALSE, cmd_on := TRUE, ena_on := TRUE, lim_off := FALSE);
  ASSERT_TRUE(w.valve);
  w(cmd_on := FALSE, ena_on := FALSE);
  ASSERT_TRUE(w.valve);
  ADVANCE_TIME(500000000);
  w();
  ASSERT_TRUE(w.at_on);
  ASSERT_TRUE(w.valve);
END_TEST

TEST 'lim_off：OFF 端逾時與復歸不切換閥'
  VAR w : wrap_cylinder_single_lim_off; END_VAR
  w(cmd_off := TRUE, ena_off := TRUE, par_on_time := 500, par_off_time := 500);
  ASSERT_FALSE(w.valve);
  ADVANCE_TIME(600000000);
  w();
  ASSERT_TRUE(w.error_off);
  ASSERT_FALSE(w.valve);
  w(cmd_off := FALSE, cmd_reset := TRUE);
  ASSERT_FALSE(w.error_off);
  ASSERT_FALSE(w.valve);
END_TEST
