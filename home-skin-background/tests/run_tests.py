#!/usr/bin/env python3
"""Plain Lua/LuaJIT tests; no asset-bundle processing or client deployment."""
import importlib.util
import json
import os
from pathlib import Path
import unittest

from lupa.luajit21 import LuaRuntime

ROOT = Path(__file__).resolve().parents[1]
PLAIN_LUA = Path(os.environ.get('R1999_PLAIN_LUA_DIR', str(ROOT.parent / 'plain-lua')))
GAME_DATA = Path(os.environ.get('ENIGMA_BATTLE_DATA_DIR', str(ROOT.parent / 'data/excel2json')))
spec = importlib.util.spec_from_file_location('home_builder', ROOT / 'tools/build.py')
builder = importlib.util.module_from_spec(spec)
spec.loader.exec_module(builder)


class Lifecycle(unittest.TestCase):
    def run_case(self, name):
        runtime = LuaRuntime(encoding=None, unpack_returned_tuples=True)
        runtime.globals().Controller = runtime.execute((ROOT / 'src/controller.lua').read_bytes())
        runtime.execute((ROOT / 'tests/lifecycle.lua').read_bytes())
        runtime.globals()[name.encode()]()


for name in [line.split('(')[0].split()[1] for line in (ROOT / 'tests/lifecycle.lua').read_text().splitlines() if line.startswith('function test_')]:
    setattr(Lifecycle, name, lambda self, name=name: self.run_case(name))


class Geometry(unittest.TestCase):
    def test_world_canvas_follows_the_container_visibility(self):
        runtime = LuaRuntime(encoding=None, unpack_returned_tuples=True)
        driver = runtime.execute((ROOT / 'src/unity_driver.lua').read_bytes())
        runtime.execute((ROOT / 'tests/recovery.lua').read_bytes())
        runtime.globals().test_detached_canvas_respects_native_container_hiding(driver)

    def test_zero_blur_uses_the_native_visibility_rule(self):
        runtime = LuaRuntime(encoding=None, unpack_returned_tuples=True)
        driver = runtime.execute((ROOT / 'src/unity_driver.lua').read_bytes())
        runtime.execute((ROOT / 'tests/recovery.lua').read_bytes())
        runtime.globals().test_zero_blur_does_not_hide_a_normal_home_view(driver)

    def test_late_discovery_rejects_closed_failed_and_stale_views(self):
        runtime = LuaRuntime(encoding=None, unpack_returned_tuples=True)
        driver = runtime.execute((ROOT / 'src/unity_driver.lua').read_bytes())
        runtime.execute((ROOT / 'tests/recovery.lua').read_bytes())
        runtime.globals().test_discovery_only_returns_completed_views_from_current_containers(driver)

    def test_camera_fitting_caches_materials_and_preserves_original_character(self):
        runtime = LuaRuntime(encoding=None, unpack_returned_tuples=True)
        driver = runtime.execute((ROOT / 'src/unity_driver.lua').read_bytes())
        runtime.execute((ROOT / 'tests/camera.lua').read_bytes())
        runtime.globals().test_camera_fitting_caches_material_queries_and_never_edits_the_character(driver)

    def test_real_visibility_policy_keeps_hidden_menu_and_excludes_other_fullscreens(self):
        runtime = LuaRuntime(encoding=None, unpack_returned_tuples=True)
        runtime.execute(b'''
            gohelper={isNil=function(value) return value==nil end}
            ViewName={MainView='main',MainThumbnailView='thumbnail'} ViewType={Full=1}
            openViews={}
            ViewMgr={instance={isOpen=function(_,name) for _,v in ipairs(openViews) do if v==name then return true end end return false end,
                getOpenViewNameList=function() return openViews end,getSetting=function() return {viewType=1} end}}
            visibleView={viewGO={activeInHierarchy=true},_golightspine={activeInHierarchy=true},_showInScene=true}
            flags={rootVisible=true,menuVisible=false,frame=false}
        ''')
        driver = runtime.execute((ROOT / 'src/unity_driver.lua').read_bytes())
        root = runtime.globals()
        self.assertTrue(driver.isVisible(root.visibleView, b'main', root.flags))
        runtime.execute(b"openViews={'thumbnail'}")
        self.assertFalse(driver.isVisible(root.visibleView, b'main', root.flags)[0])
        self.assertTrue(driver.isVisible(root.visibleView, b'thumbnail', root.flags))
        runtime.execute(b"openViews={'thumbnail','battle'}")
        self.assertFalse(driver.isVisible(root.visibleView, b'thumbnail', root.flags)[0])
        runtime.execute(b"openViews={} visibleView._golightspine.activeInHierarchy=false")
        self.assertFalse(driver.isVisible(root.visibleView, b'main', root.flags)[0])

    def test_stale_skin_configuration_is_not_used_during_a_failed_model_change(self):
        runtime = LuaRuntime(encoding=None, unpack_returned_tuples=True)
        driver = runtime.execute((ROOT / 'src/unity_driver.lua').read_bytes())
        view = runtime.table_from({b'_heroSkinConfig':runtime.table_from({b'id':313403}),b'_skinId':313402})
        self.assertIsNone(driver.getSkin(view))
        view[b'_skinId']=313403
        self.assertEqual(driver.getSkin(view)[b'id'],313403)

    def test_cover_preserves_aspect_without_empty_borders(self):
        driver = LuaRuntime(encoding=None, unpack_returned_tuples=True).execute((ROOT / 'src/unity_driver.lua').read_bytes())
        for target in [(16,9),(9,16),(21,9),(4,3)]:
            for image in [(16,9),(9,16),(1,1),(3,4)]:
                width,height = driver.coverSize(*target,*image)
                self.assertGreaterEqual(width+1e-8,target[0])
                self.assertGreaterEqual(height+1e-8,target[1])
                self.assertAlmostEqual(width/height,image[0]/image[1])

    def test_zero_dimensions_are_rejected(self):
        driver = LuaRuntime(encoding=None, unpack_returned_tuples=True).execute((ROOT / 'src/unity_driver.lua').read_bytes())
        with self.assertRaises(Exception): driver.coverSize(16,9,0,10)


class NativeModuleCompatibility(unittest.TestCase):
    def test_all_skin_configurations_select_their_native_background_paths(self):
        runtime = LuaRuntime(encoding=None, unpack_returned_tuples=True)
        runtime.globals().Controller = runtime.execute((ROOT / 'src/controller.lua').read_bytes())
        service = runtime.execute(b'''return Controller.create({}, {
            get=function(k,d) return d end,set=function() end,save=function() end})''')
        rows = json.loads((GAME_DATA / 'skin.json').read_text())[1]
        dedicated, spine = 0, 0
        for row in rows:
            skin = runtime.table_from({key.encode():value.encode() if isinstance(value,str) else value
                                       for key,value in row.items() if key in ['id','live2d','live2dbg']})
            self.assertEqual(service.backgroundFor(skin,b'illustration'), (b'illustration',str(row['id']).encode()))
            if row.get('live2dbg'):
                self.assertEqual(service.backgroundFor(skin,b'l2d'), (b'l2d',str(row['live2dbg']).encode()))
                dedicated += 1
                spine += not bool(row.get('live2d'))
            else:
                self.assertEqual(service.backgroundFor(skin,b'l2d'), b'l2d')
        self.assertEqual((len(rows),dedicated,spine),(450,153,35))

    def test_background_dropdown_and_original_animation_dropdown_coexist(self):
        runtime = LuaRuntime(encoding=None, unpack_returned_tuples=True)
        runtime.execute((ROOT / 'tests/settings.lua').read_bytes())
        addon = runtime.execute(builder.addon_source('settings'))
        runtime.globals().test_combined_graphics_settings(addon)

    def test_four_real_plain_client_modules_compile_and_install(self):
        plain = PLAIN_LUA
        runtime = LuaRuntime(encoding=None, unpack_returned_tuples=True)
        runtime.execute(b'''
            BaseView={} FightBaseClass={} WeatherController={instance={}} ZProj={TweenHelper={}}
            PlayerPrefsHelper={getNumber=function(k,d) return d end,setNumber=function() end,save=function() end}
            function class(name,base) local c={};c.__index=c;setmetatable(c,{__index=base});return c end
            function logError(message) error(message) end
        ''')
        load = runtime.eval(b'function(data) return assert(loadstring(data))() end')
        for kind,name in builder.MODULES.items():
            raw = (plain / (builder.hashlib.md5(name.encode()).hexdigest()+'.luao')).read_bytes()
            result = load(builder.compile_wrapper(raw,kind))
            self.assertIsNotNone(result)
            if kind in ['main','thumbnail']:
                self.assertTrue(result[b'_homeSkinBackgroundInstalled'])
            if kind=='settings':
                self.assertTrue(result[b'_ultimateSkipSettingsInstalled'])
                self.assertTrue(result[b'_homeBackgroundSettingsInstalled'])
        self.assertFalse(runtime.globals().HomeSkinBackgroundPrototype.isEnabled())

    def test_real_preference_helper_flushes_before_saving_the_new_toggle(self):
        runtime = LuaRuntime(encoding=None, unpack_returned_tuples=True)
        runtime.execute(b'''
            pending={} disk={}
            UnityEngine={PlayerPrefs={
                HasKey=function(k) return pending[k]~=nil end,
                GetFloat=function(k) return pending[k] end,
                GetString=function(k) return pending[k] end,
                SetFloat=function(k,v) pending[k]=v end,
                SetString=function(k,v) pending[k]=v end,
                Save=function() for k,v in pairs(pending) do disk[k]=v end end,
            }}
            TaskDispatcher={runDelay=function() end}
            function logError(message) error(message) end
        ''')
        name = 'framework/storage/PlayerPrefsHelper.lua'
        raw = (PLAIN_LUA / (builder.hashlib.md5(name.encode()).hexdigest()+'.luao')).read_bytes()
        runtime.globals().PlayerPrefsHelper = runtime.eval(b'function(data) return assert(loadstring(data))() end')(raw)
        service = runtime.execute(builder.service_source())
        service.setEnabled(True)
        self.assertEqual(runtime.globals().disk[b'CodexHomeSkinBackgroundV1'], 1)
        service.setEnabled(False)
        self.assertEqual(runtime.globals().disk[b'CodexHomeSkinBackgroundV1'], 0)
        service.setSource(b'illustration')
        service.setBrightness(2)
        self.assertEqual(runtime.globals().disk[b'CodexHomeSkinBackgroundSourceV1'], 0)
        self.assertEqual(runtime.globals().disk[b'CodexHomeSceneBrightnessV1'], 2)
        self.assertEqual(service.getSource(), b'illustration')
        self.assertEqual(service.getBrightness(), 2)
        service.setBrightness(3)
        self.assertEqual(runtime.globals().disk[b'CodexHomeSceneBrightnessV1'], 3)
        self.assertEqual(service.getDimAlpha(), 1)

    def test_missing_image_component_cleans_up_the_partly_created_node(self):
        runtime = LuaRuntime(encoding=None, unpack_returned_tuples=True)
        runtime.execute(b'''
            created={}
            gohelper={create2d=function() return created end,
                onceAddComponent=function() error('component absent') end,
                destroy=function(node) node.destroyed=true end}
        ''')
        driver = runtime.execute((ROOT / 'src/unity_driver.lua').read_bytes())
        with self.assertRaises(Exception): driver.createRequest(runtime.table_from({b'viewGO':runtime.table()}))
        self.assertTrue(runtime.globals().created[b'destroyed'])

    def test_camera_follow_uses_the_native_late_update_event(self):
        runtime = LuaRuntime(encoding=None, unpack_returned_tuples=True)
        runtime.execute(b'''
            LateUpdateBeat={Add=function(self,cb,obj) self.callback=cb;self.owner=obj end,
                Remove=function(self,cb,obj) assert(cb==self.callback and obj==self.owner);self.callback=nil end}
        ''')
        driver = runtime.execute((ROOT / 'src/unity_driver.lua').read_bytes())
        callback = runtime.eval(b'function() end')
        owner = runtime.table()
        driver.watch(callback, owner)
        self.assertIsNotNone(runtime.globals().LateUpdateBeat[b'callback'])
        driver.unwatch(callback, owner)
        self.assertIsNone(runtime.globals().LateUpdateBeat[b'callback'])

    def test_builder_rejects_non_luajit_input(self):
        with self.assertRaises(ValueError): builder.compile_wrapper(b'not a plain LuaJIT module','main')


class WorldCanvas(unittest.TestCase):
    def run_case(self, name):
        runtime = LuaRuntime(encoding=None, unpack_returned_tuples=True)
        runtime.globals().Controller = runtime.execute((ROOT / 'src/controller.lua').read_bytes())
        driver = runtime.execute((ROOT / 'src/unity_driver.lua').read_bytes())
        runtime.execute((ROOT / 'tests/camera.lua').read_bytes())
        runtime.globals()[name.encode()](driver)


for name in [line.split('(')[0].split()[1] for line in (ROOT / 'tests/camera.lua').read_text().splitlines()
             if line.startswith('function test_') and not line.startswith('function test_camera_fitting')]:
    setattr(WorldCanvas, name, lambda self, name=name: self.run_case(name))


class HomeControls(unittest.TestCase):
    def run_case(self, name):
        runtime = LuaRuntime(encoding=None, unpack_returned_tuples=True)
        controls = runtime.execute((ROOT / 'src/controls.lua').read_bytes())
        runtime.execute((ROOT / 'tests/controls.lua').read_bytes())
        runtime.globals()[name.encode()](controls)


for name in [line.split('(')[0].split()[1] for line in (ROOT / 'tests/controls.lua').read_text().splitlines() if line.startswith('function test_')]:
    setattr(HomeControls, name, lambda self, name=name: self.run_case(name))


class QteDamageFloat(unittest.TestCase):
    def run_case(self, name):
        runtime = LuaRuntime(encoding=None, unpack_returned_tuples=True)
        guard = runtime.execute((ROOT / 'src/qte_damage_float.lua').read_bytes())
        runtime.execute((ROOT / 'tests/qte_float.lua').read_bytes())
        runtime.globals()[name.encode()](guard)


for name in [line.split('(')[0].split()[1] for line in (ROOT / 'tests/qte_float.lua').read_text().splitlines() if line.startswith('function test_')]:
    setattr(QteDamageFloat, name, lambda self, name=name: self.run_case(name))


class ExistingBattleBehavior(unittest.TestCase):
    """Reuse existing behavioral fixtures with plain modules, not the old bundle builder."""
    def run_case(self, case):
        runtime = LuaRuntime(encoding=None, unpack_returned_tuples=True)
        legacy = ROOT.parent / 'ultimate-skip'
        plain = PLAIN_LUA
        runtime.execute((legacy / 'tests/harness.lua').read_bytes())
        load = runtime.eval(b'function(data) return assert(loadstring(data))() end')
        modules = {
            'FightDataHelper':'modules/logic/fight/model/datahelper/FightDataHelper.lua',
            'FightCardDataHelper':'modules/logic/fight/model/datahelper/FightCardDataHelper.lua',
            'FightCalculateDataMgr':'modules/logic/fight/model/data/FightCalculateDataMgr.lua',
            'FightRoundData':'modules/logic/fight/model/data/FightRoundData.lua',
            'FightEffectBase':'modules/logic/fight/system/work/FightEffectBase.lua',
            'FightWorkEffectDamage':'modules/logic/fight/system/work/FightWorkEffectDamage.lua',
            'FightWorkNuoDiKaRandomAttack341':'modules/logic/fight/system/work/FightWorkNuoDiKaRandomAttack341.lua',
            'FightWorkNuoDiKaTeamAttack342':'modules/logic/fight/system/work/FightWorkNuoDiKaTeamAttack342.lua',
            'FightWorkEffectHeal':'modules/logic/fight/system/work/FightWorkEffectHeal.lua',
            'FightWorkExPointChange':'modules/logic/fight/system/work/FightWorkExPointChange.lua',
            'FightWorkEffectShield':'modules/logic/fight/system/work/FightWorkEffectShield.lua',
            'FightWorkEffectShieldChange':'modules/logic/fight/system/work/FightWorkEffectShieldChange.lua',
            'FightWorkEffectShieldDel':'modules/logic/fight/system/work/FightWorkEffectShieldDel.lua',
            'FightStepEffectFlow':'modules/logic/fight/system/work/FightStepEffectFlow.lua',
            'FightWorkStepBuff':'modules/logic/fight/system/work/FightWorkStepBuff.lua',
            'FightWorkBuffAddContainer':'modules/logic/fight/system/work/FightWorkBuffAddContainer.lua',
            'FightWorkDeadContainer':'modules/logic/fight/system/work/FightWorkDeadContainer.lua',
            'FightWorkEffectDeadNew':'modules/logic/fight/system/work/FightWorkEffectDeadNew.lua',
            'FightWorkEffectDeadPerformance':'modules/logic/fight/system/work/FightWorkEffectDeadPerformance.lua',
            'FightWorkSkillFinallyHeal':'modules/logic/fight/system/work/FightWorkSkillFinallyHeal.lua',
            'FightStepEffectWork':'modules/logic/fight/system/work/FightStepEffectWork.lua',
            'FightWorkFunction':'modules/logic/fight/system/work/FightWorkFunction.lua',
            'FightWorkDelayTimer':'modules/logic/fight/system/work/FightWorkDelayTimer.lua',
            'FightWorkTimelineItem':'modules/logic/fight/system/work/FightWorkTimelineItem.lua',
            'FightStepBuilder':'modules/logic/fight/system/flow/FightStepBuilder.lua',
        }
        for name, path in modules.items():
            raw = (plain / (builder.hashlib.md5(path.encode()).hexdigest()+'.luao')).read_bytes()
            runtime.globals()[name.encode()] = load(raw)
        path = builder.MODULES['battle']
        raw = (plain / (builder.hashlib.md5(path.encode()).hexdigest()+'.luao')).read_bytes()
        runtime.globals().FightSkillComp = load(builder.compile_wrapper(raw,'battle'))
        runtime.execute((legacy / 'tests/behavior.lua').read_bytes())
        runtime.execute((legacy / 'tests/nautika.lua').read_bytes())
        runtime.globals()[case.encode()]()


for case in ['test_damage_heal_once','test_lethal_damage_before_finish','test_buff_and_damage_once',
             'test_heal_crit_buff_removal_and_shield_absorption','test_resource_and_shield_changes_once',
             'test_death_not_ready_preserves_original','test_unhandled_paths_use_original',
             'test_two_modes_and_legacy_preferences','test_ordinary_skills_and_additional_timelines',
             'test_reported_ultimate_variants_and_device_slots','test_camera_preparation_and_fallback']:
    setattr(ExistingBattleBehavior,case,lambda self,case=case:self.run_case(case))


for case in [line.split('(')[0].split()[1] for line in
             (ROOT.parent / 'ultimate-skip/tests/nautika.lua').read_text().splitlines()
             if line.startswith('function test_')]:
    setattr(ExistingBattleBehavior,case,lambda self,case=case:self.run_case(case))


if __name__ == '__main__':
    unittest.main(verbosity=2)
