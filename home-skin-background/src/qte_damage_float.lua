local Guard = {}
local unpackValues = unpack or table.unpack
local writer, writerChecked

local function pack(...) return {n=select('#', ...), ...} end

local function log(message)
    if not writerChecked then
        writerChecked = true
        local ok, value = pcall(function()
            local ffi = require('ffi')
            pcall(ffi.cdef, 'void ultimate_hook_log(const char *message);')
            local lib = ffi.load('ultimate-skip-hook.dll')
            return function(text) lib.ultimate_hook_log(text .. '\r\n') end
        end)
        if ok then writer = value end
    end
    if writer then pcall(writer, '[QteDamageFloat] ' .. message) end
end

local function qteSkill(skillId)
    local config = rawget(_G, 'lua_fight_qte_skillgroup')
    for _, row in pairs(config and (config.configList or config.configDict) or {}) do
        if tonumber(skillId) and tonumber(skillId) > 0
            and (tonumber(row.activeId) == tonumber(skillId) or tonumber(row.endId) == tonumber(skillId)) then
            return true
        end
    end
    return false
end

local function primaryDamage(effect)
    local enum = rawget(_G, 'FightEnum')
    local types = enum and enum.EffectType
    return types and effect and (effect.effectType == types.DAMAGE or effect.effectType == types.CRIT)
end

local function eligibleStep(step)
    local enum = rawget(_G, 'FightEnum')
    return step and enum and enum.ActType and step.actType == enum.ActType.SKILL
        and not step.isFakeStep and not step.editorPlaySkill and qteSkill(step.actId)
end

local function observeHitClass(cls)
    if not cls or cls._codexQteFloatHitObserved or type(cls._playDefHit) ~= 'function' then return end
    local original = cls._playDefHit
    cls._playDefHit = function(self, defender, effect, ...)
        if eligibleStep(self.fightStepData) and primaryDamage(effect) and effect.hurtInfo then
            effect.hurtInfo._codexQteTimelineHitSeen = true
        end
        return original(self, defender, effect, ...)
    end
    cls._codexQteFloatHitObserved = true
end

local function repair(step, logger)
    local helper, manager = rawget(_G, 'FightHelper'), rawget(_G, 'FightFloatMgr')
    local enum = rawget(_G, 'FightEnum')
    if not helper or not manager or not manager.instance or not enum then return end
    for _, effect in ipairs(step.actEffect or {}) do
        local hurt = effect.hurtInfo
        -- A timeline can consume a hit while its float ratio is zero or
        -- incomplete. Never replay the effect or apply its HP/shield loss.
        if primaryDamage(effect) and hurt and hurt._codexQteTimelineHitSeen
            and type(effect.isDone) == 'function' and effect:isDone() then
            local total = tonumber(hurt.damage) or 0
            local shown = math.max(0, tonumber(hurt.client_floatNum) or 0)
            local remaining = total - shown
            local target = remaining > 0 and helper.getEntity(effect.targetId)
            if target and not target:isMySide() then
                local crit = effect.effectType == enum.EffectType.CRIT
                local floats = enum.FloatType
                local kind = crit and (hurt.careerRestraint and floats.crit_restrain or floats.crit_damage)
                    or (hurt.careerRestraint and floats.restrain or floats.damage)
                manager.instance:float(effect.targetId, kind, remaining, nil, effect.effectNum1 == 1)
                hurt.client_floatNum = total
                logger('skill=' .. tostring(step.actId) .. ' target=' .. tostring(effect.targetId)
                    .. ' missing=' .. tostring(remaining) .. ' shown=' .. tostring(shown))
            end
        end
    end
end

function Guard.install(cls, logger)
    if cls._codexQteFloatGuardInstalled then return Guard end
    logger = logger or log
    local original = assert(cls.registPlaySkillWork, 'primary skill registration is missing')
    cls.registPlaySkillWork = function(self, skillId, step, ...)
        local work = original(self, skillId, step, ...)
        if not work or not eligibleStep(step) or not self.entity or not self.entity:isMySide()
            or step.fromId ~= self.entity.id or type(work.afterPlayTimeline) ~= 'function' then return work end
        observeHitClass(cls.FrameEventHandlerCls and cls.FrameEventHandlerCls[3]
            or rawget(_G, 'FightTLEventDefHit'))
        local after = work.afterPlayTimeline
        work.afterPlayTimeline = function(current, ...)
            local results = pack(after(current, ...))
            if not current.IS_DISPOSED and not current.WORK_IS_FINISHED then
                local ok, reason = pcall(repair, step, logger)
                if not ok then logger('repair unavailable: ' .. tostring(reason)) end
            end
            return unpackValues(results, 1, results.n)
        end
        return work
    end
    cls._codexQteFloatGuardInstalled = true
    return Guard
end

return Guard
