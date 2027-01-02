(* 草稿：單動氣缸 cylinder_single_0lim 行為測試（尚待使用者確認）。 *)

TEST '0lim：初始化不切換閥'
  VAR w : wrap_cylinder_single_0lim; END_VAR
  w(par_on_time := 400, par_off_time := 400);
  ASSERT_FALSE(w.valve);
  ASSERT_FALSE(w.at_on);
  ADVANCE_TIME(500000000);
  w();
  ASSERT_FALSE(w.valve);
  ASSERT_TRUE(w.at_off);
END_TEST

TEST '0lim：兩方向以時間到位'
  VAR w : wrap_cylinder_single_0lim; END_VAR
  w(par_on_time := 500, par_off_time := 400);
  w(cmd_on := TRUE, ena_on := TRUE);
  ASSERT_TRUE(w.valve);
  ASSERT_FALSE(w.at_off);
  ADVANCE_TIME(400000000);
  w();
  ASSERT_FALSE(w.at_on);
  ADVANCE_TIME(200000000);
  w();
  ASSERT_TRUE(w.at_on);
  w(cmd_on := FALSE, cmd_off := TRUE, ena_off := TRUE);
  ASSERT_FALSE(w.valve);
  ASSERT_FALSE(w.at_on);
  ADVANCE_TIME(500000000);
  w();
  ASSERT_TRUE(w.at_off);
END_TEST

TEST '0lim：按一下保持與動作中立即停止與到位後停止'
  VAR w : wrap_cylinder_single_0lim; END_VAR
  w(ena_man := TRUE, ena_on := TRUE, ena_off := TRUE, par_on_time := 400, par_off_time := 400);
  w(man_on := TRUE);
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
  ADVANCE_TIME(500000000);
  w();
  ASSERT_TRUE(w.at_off);
  w(ena_man := FALSE, cmd_on := TRUE, ena_on := TRUE);
  ASSERT_TRUE(w.valve);
  w(cmd_on := FALSE, ena_on := FALSE);
  ASSERT_TRUE(w.valve);
  ADVANCE_TIME(500000000);
  w();
  ASSERT_TRUE(w.at_on);
  ASSERT_TRUE(w.valve);
END_TEST
