-- Exercise the real 4.0 round preprocessing and effect handlers. The 341/342
-- preview records share hurtInfo with real commits, which must execute once.
local types = FightEnum.EffectType

local function equal(actual, expected, label)
    assert(actual == expected, string.format("%s: got %s, expected %s", label, tostring(actual), tostring(expected)))
end

local function preview(target, amount, mass, critical)
    local value = effect(mass and types.NUODIKATEAMATTACK or types.NUODIKARANDOMATTACK, target.id, amount)
    value.configEffect = 60209
    value.effectNum1 = critical and types.CRIT or types.DAMAGE
    return value
end

local function commit(target, amount, critical)
    -- Version 7 sends paired critical commits as DAMAGE so the original client
    -- pairs them. Their actual critical result remains in hurtInfo.
    local value = effect(types.DAMAGE, target.id, amount)
    value.configEffect = 60209
    value.hurtInfo.hurtEffect = critical and types.CRIT or types.DAMAGE
    value.hurtInfo.critical = critical == true
    return value
end

local function prepare(actor, effects)
    local step = {actType=FightEnum.ActType.SKILL, actId=31200131, fromId=actor.id,
        cardIndex=1, supportHeroId=0, actEffect=effects}
    lua_skill.configDict[step.actId] = {isBigSkill=1}
    for i, value in ipairs(effects) do
        FightRoundData.processNuoDiKaUniqueDamage({}, effects, i, value)
    end
    return step, makeComponent(actor):registPlaySkillWork(step.actId, step)
end

local function postSkill(step)
    for _, work in ipairs(FightStepBuilder._buildEffectWorks(step)) do work:start() end
end

function test_nautika_thirty_random_hits_and_team_hit_display_once()
    resetState()
    UltimateSkipPrototype.setEnabled(true)
    local actor = makeEntity("nautika", 1000, true, 3120)
    local enemy = makeEntity("boss", 20000000, false)
    local effects = {}
    for i=1,30 do effects[#effects+1] = preview(enemy, 475456, false, true) end
    effects[#effects+1] = preview(enemy, 695502, true, true)
    for i=1,30 do effects[#effects+1] = commit(enemy, 475456, true) end
    effects[#effects+1] = commit(enemy, 695502, true)
    local step, work = prepare(actor, effects)
    assert(effects[32].custom_nuoDiKaDamageSign, "real preprocessing must mark paired commits")
    work:startTimeline(); runTimers()
    equal(enemy.mo.currentHp, 5040818, "all server damage applies to the model")
    equal(enemy.nameUI.hp, 5040818, "all paired hits appear on the health bar")
    equal(#FightFloatMgr.instance.values, 31, "one float for each real hit")
    local total = 0
    for _, value in ipairs(FightFloatMgr.instance.values) do
        total = total + value.amount
        equal(value.kind, FightEnum.FloatType.crit_damage, "paired critical result is retained")
    end
    equal(total, 14959182, "the displayed total equals the server total")
    equal(effects[1]:isDone(), nil, "preview remains owned by the post-skill flow")
    postSkill(step)
    equal(enemy.mo.currentHp, 5040818, "shared preview hurtInfo does not repeat HP loss")
    equal(enemy.nameUI.hp, 5040818, "post-skill flow does not repeat health display")
    equal(#FightFloatMgr.instance.values, 31, "post-skill flow does not repeat floats")
    assert(work.WORK_IS_FINISHED, "ultimate must finish")
end

function test_nautika_shield_absorption_displays_damage_and_shield_once()
    resetState()
    UltimateSkipPrototype.setEnabled(true)
    local actor = makeEntity("nautika", 1000, true, 3120)
    local enemy = makeEntity("enemy", 1000, false)
    enemy.mo.shieldValue, enemy.nameUI._curShield = 200, 200
    local hit = commit(enemy, 100, false)
    hit.hurtInfo.reduceHp = -20
    hit.hurtInfo.absorbHurtParam = "shield-80"
    local step, work = prepare(actor, {preview(enemy,100), hit})
    work:startTimeline(); runTimers()
    equal(enemy.mo.currentHp, 980, "absorbed hit model health")
    equal(enemy.nameUI.hp, 980, "absorbed hit displayed health")
    equal(enemy.mo.shieldValue, 120, "absorbed hit model shield")
    equal(enemy.nameUI._curShield, 120, "absorbed hit displayed shield")
    equal(#FightFloatMgr.instance.values, 1, "absorbed hit displays once")
    equal(FightFloatMgr.instance.values[1].amount, 100, "absorption retains full damage float")
    equal(FightFloatMgr.instance.values[1].kind, FightEnum.FloatType.damage, "ordinary hit stays ordinary")
    postSkill(step)
    equal(enemy.mo.currentHp, 980, "absorption not applied twice")
    equal(enemy.mo.shieldValue, 120, "shield not deducted twice")
    equal(#FightFloatMgr.instance.values, 1, "absorption float not repeated")
end

function test_nautika_paired_shield_record_displays_once()
    resetState()
    UltimateSkipPrototype.setEnabled(true)
    local actor = makeEntity("nautika", 1000, true, 3120)
    local enemy = makeEntity("enemy", 1000, false)
    enemy.mo.shieldValue, enemy.nameUI._curShield = 200, 200
    local shield = effect(types.SHIELD, enemy.id, 120)
    shield.configEffect = 60209
    local step, work = prepare(actor, {preview(enemy,80), shield})
    assert(shield.custom_nuoDiKaDamageSign, "real preprocessing must mark paired shield records")
    work:startTimeline(); runTimers()
    equal(enemy.mo.currentHp, 1000, "shield-only hit does not reduce health")
    equal(enemy.mo.shieldValue, 120, "paired shield record updates model")
    equal(enemy.nameUI._curShield, 120, "paired shield record updates display")
    equal(#FightFloatMgr.instance.values, 1, "shield hit float once")
    equal(FightFloatMgr.instance.values[1].amount, 80, "shield loss displayed")
    postSkill(step)
    equal(#FightFloatMgr.instance.values, 1, "shield hit float not repeated")
end

function test_nautika_completed_hits_are_not_replayed()
    resetState()
    UltimateSkipPrototype.setEnabled(true)
    local actor = makeEntity("nautika", 1000, true, 3120)
    local enemy = makeEntity("enemy", 900, false)
    local finished, pending = commit(enemy,100), commit(enemy,200)
    finished:setDone()
    local step, work = prepare(actor, {preview(enemy,100),preview(enemy,200),finished,pending})
    work:startTimeline(); runTimers()
    equal(enemy.mo.currentHp, 700, "only pending model damage applies")
    equal(enemy.nameUI.hp, 700, "only pending damage displays")
    equal(#FightFloatMgr.instance.values, 1, "completed hit does not float again")
    assert(finished.custom_nuoDiKaDamageSign, "completed record remains untouched")
    postSkill(step)
    equal(enemy.mo.currentHp, 700, "completed and pending hits are not replayed")
end

function test_nautika_normal_playback_and_fallback_keep_timeline_markers()
    for _, mode in ipairs({"normal","death","build"}) do
        resetState()
        UltimateSkipPrototype.setEnabled(mode ~= "normal")
        local actor = makeEntity("nautika", 1000, true, 3120)
        local enemy = makeEntity("enemy", 1000, false)
        local hit1, hit2 = commit(enemy,100,true), commit(enemy,200,true)
        local effects = {preview(enemy,100),preview(enemy,200),hit1,hit2}
        if mode == "death" then effects[#effects+1] = effect(types.DEAD,enemy.id,0) end
        local step, work = prepare(actor, effects)
        local create, logger, count = FightWorkEffectDamage.New, logError, 0
        if mode == "build" then
            FightWorkEffectDamage.New = function(...)
                count = count + 1
                if count == 2 then error("second effect construction fails") end
                return create(...)
            end
            logError = function() end
        end
        work:startTimeline(); runTimers()
        FightWorkEffectDamage.New, logError = create, logger
        assert(work.originalPlayed, mode .. " must retain original playback")
        for _, hit in ipairs({hit1,hit2}) do
            assert(hit.custom_nuoDiKaDamageSign, mode .. " must keep the animation marker")
            equal(hit.effectType, types.DAMAGE, mode .. " must keep the original pairing type")
        end
        equal(enemy.mo.currentHp, 1000, mode .. " must not apply early damage")
    end
end
