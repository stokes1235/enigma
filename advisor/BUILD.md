# 本地构建与验证

桌面端是独立 Rust 工作区，使用 Win32/GDI，直接嵌入中文索引和示例。以下命令从 Enigma 根目录执行，需已有项目工具链、对应的 Windows 目标与链接器。可按本机工具链将 Windows GNU 目标替换为 MSVC。

```sh
cargo test --manifest-path advisor/Cargo.toml --locked
cargo build --manifest-path advisor/Cargo.toml --locked --release --target x86_64-pc-windows-gnu
cargo build --locked --release --target x86_64-pc-windows-gnu -p gameserver --bin gameserver
```

两份产物分别在 `advisor/target` 和根目录的 `target` 下。设置过 `CARGO_TARGET_DIR` 时以其为准。两份可执行文件复制到同一个 Server 目录。

## 数据和测试

测试使用匹配的 `data/excel2json`。对战斗引擎可指定 `ENIGMA_BATTLE_DATA_DIR`。更新本地游戏表时，按需刷新资源。

```sh
cargo test -p battle --lib -- auto_battle schedule::tests::liang schedule::tests::cornerstone_joe schedule::tests::moldir schedule::tests::psychube_ultimates manager::ex_point::ultimate_spend schedule::tests::actions::resources::conduit mechanic::impromptu schedule::tests::mechanics
cargo test -p gameserver --bin gameserver player::battle
ENIGMA_ADVISOR_SAMPLE=/tmp/turn.json cargo test -p gameserver --bin gameserver advisor_emits_live_snapshot_plans_and_clears_when_finished
python3 advisor/tools/demo.py /tmp/turn.json
python3 advisor/tools/demo.py --teams inspire.json device.json blood.json electric.json liang.json poison.json mixed.json counter.json ritual.json hybrid.json
python3 advisor/tools/names.py --config data/excel2json --zh /path/to/language_zh.json --supplement /path/to/cn-names-directory
```

`--zh` 读取本地中文表，`--supplement` 读取已有的角色、心相和补充名称表。若更新演示数据，请选择含多套建议的有效战局，并检查相应的示例与界面测试。`--teams` 的 10 份快照按上面的顺序排列，与小窗的示例名称对应。示例须为可公开的本地测试数据，工具只做有限的字段过滤和实体编号替换。更新后重新构建小窗。命令行 `r1999-advisor.exe --demo` 进入内置示例，`--file PATH` 预览指定的单份服务端快照并随文件更新，预览模式不要求服务进程存在。

## 接口

- `gameserver/src/player/battle/advisor.rs` 负责提交后发布、单个待处理任务、版本淘汰和后台计算。战斗回包前只共享 Arc 持有的只读战局，后台线程负责快照序列化、写入和试算。Windows 上仅有一个低于普通优先级的试算工作线程。新版本替换旧任务后，在规划和试算边界检查取消。环境变量 `ENIGMA_ADVISOR_PATH` 可覆盖两个程序的默认快照路径，联调时建议使用同一绝对路径。服务端把空字符串视为禁用。
- `battle/src/engine/runtime/advice.rs` 在默认牌序验证后尝试至多 10 个提案，最多收集 4 个有效候选。计算超过 680 毫秒且已有三套，或超过 1550 毫秒已有两套，或超过 2050 毫秒已有一套时停止追加。去重后展示最多三套。
- `auto_battle/advice_moves.rs` 只复制手牌进行候选搜索，每层保留三条路径，最多移动三次，每次重算相邻合牌和激情缺口。实际升星、激情和发牌以引擎整轮结算为准。`advice_order.rs` 按印牌、铺垫、伤害与记录效果调整顺序。`runtime/advice/tuning.rs` 在副本上执行适用的调律请求，再按新手牌规划。旧版调律存档跳过调律建议。
- `auto_battle/advice_presets.rs` 复用引擎已解析的战斗标签和实际资源。对应标签有 105 燃烧、106 燃血、107 中毒、108 仪式、109 或 130 升阶、110 额外行动、111 薪血、112 电能、113 启示、114 余辉、115 位移、118 反击、119 追击、124 刺杀、125 子弹、131 术具、132 洞知。角色标签与候选的 preset 编号分开，10701 表示默认毒队，10801 / 10802 分别为仪式爆发与留大，11801 / 11802 / 11803 分别为反击护盾、主动进攻和反制接仪式，11201 电场，11301 / 11302 分别为增加次数与提高倍率，13101 术具配能，31101 至 31103 为梁月红、绿、平衡。预设只改变候选，自动出牌仍走原本的 Auto 模式。
- `auto_battle/advice_links.rs` 在合法起手中寻找两位存活角色可以完成的配合，按出第一张之后的牌列校验第二张。最终联动从试算后的实际步骤中匹配。非同目标的单体挂毒和转化不能配成一组。术具推荐按当前组试算，省去寻找手动切组的额外模拟。
- `runtime/advice/metrics.rs` 的记录器仅挂在临时试算副本上。记录玩家出招、术具阶段和下一次决策的实际结果。梁月以出牌事件读取落区，以配置中的技能编号识别额外行动并统计对敌命中，计入护盾吸收。无须额外模拟。固定手牌测试在 `runtime/tests/auto_battle/advice/teams.rs`。
- 从开始计算起，第 2 至 4 轮分别在 3250、4550、5500 毫秒以内才启动新的试算。已开始的单轮可以超时完成。每次加深优先考虑两条路线。预选在 1100 毫秒内完成时，第三套也可以续算一轮。重排时优先判断胜负、存活和适用的本轮即兴总倍率，再结合资源使用情况，按 100%、85%、72%、61% 折算各轮得分或伤害，末轮资源加成不超过本轮候选最佳收益的 10%。深度不齐时沿用上次完成的排序。
- 输出 JSON 版本为 5，小窗兼容版本 1 至 4。在既有 plans 和 cycle 中新增 `link` 和 `metrics`。link 为两处从 1 开始的步骤号和配合类型。blood 与 electric 的三个值分别为起手、我方出招后、结算后。device 给出 energy、spent、left、casts、paid、costs、damage、exact。impromptu 的 rate 和 total 为千分数。
- liang 中 initial 和 remaining 按红、绿顺序使用半点单位。colors 按实际打出的手牌排列，0 区外、1 绿、2 红、3 重叠。claws 的 0、1、2 代表虎、影、疾。triggers 是从 1 开始的打出序号，小窗换算成包含移牌的步骤号。clawDamage 为三类技能合计直伤。threshold 为决策时门槛。实际结算由战斗引擎按每个触发时点的状态执行。调律路线的牌位仅适用于试算出的新手牌，实战需等调律成功同步后再给牌位。
- `pid`、`seq`、`timestampMs` 标识服务端及更新顺序，`decision` 关联同一次决策中的 `thinking`、`first`、`comparing`、`ready`。快速完成时可能合并更新。另有 `waiting`、`paused`、`qte`、`unavailable`、`ended`。洞知复用引擎的专用规划器，当次只提示一个操作。

- 手动刷新复用写入线程和原有计算线程。实战小窗把进程号、战斗号、决策版本用空格分隔，先写临时文件，再原子替换快照路径后追加 `.refresh` 的文件。仅战斗中有空闲轮询，每 100 毫秒检查一次。文件读写在队列锁之外。只在三个字段匹配时重算，输入固定为服务端最近一次已提交的只读战局。重算递增 decision，旧调律或旧回合的请求自动失效。小窗收到新版本前隐藏旧方案，3 秒未收到确认则允许重试。

## 仪式和反击

- v5 在 plans 与 cycle 的 metrics 中加入可选的 ritual 和 counter。两位在场存活角色带有同一标签，或有一位带该标签并持有相应可选牌时开始记录。使用当前生效的狂想标签。试算时间、队列和候选上限沿用 v4。
- ritual 从 AllyAction 中统计我方实际完成的大招次数 casts 和动作伤害 damage，通过 UltimateMoxiePaid 统计实际消耗的普通激情 spent。ready 与下轮发牌后可用的大招持有者数量一致。下轮预测从 cycle 首项读取，缺少预测时保留为空。
- counter 的 forecast 取敌方攻击牌预告，attacks 为实际完成的敌方攻击动作。triggered 和 damage 只含未主动选牌的反击类行动。during 是敌方行动队列内的触发次数，proactive 为主动打出的反击类动作数。absorbed 和 lost 分别为敌方命中时的护盾吸收与实际生命损失。仪式和反击动作伤害可能与其他分类重叠，只计一次整轮收益。
