local function fixture(guard)
    FightEnum={ActType={SKILL=1},EffectType={DAMAGE=2,CRIT=3},
        FloatType={damage=10,crit_damage=11,restrain=12,crit_restrain=13}}
    lua_fight_qte_skillgroup={configList={{activeId=306621511,endId=0},{activeId=31551151,endId=31551153}}}
    local calls, logs, nativeHits, afterCalls = {}, {}, 0, 0
    local targets={enemy={isMySide=function() return false end},friend={isMySide=function() return true end}}
    FightHelper={getEntity=function(id) return targets[id] end}
    FightFloatMgr={instance={float=function(_,id,kind,amount) calls[#calls+1]={id,kind,amount} end}}
    local hit={_playDefHit=function(self,defender,effect)
        nativeHits=nativeHits+1;effect.done=true
        return 'native-hit',nil,42
    end}
    local cls={FrameEventHandlerCls={[3]=hit}}
    function cls:registPlaySkillWork(id,step,arg)
        return {argument=arg,afterPlayTimeline=function(self,value)
            afterCalls=afterCalls+1;return value,nil,99
        end}
    end
    local original=cls.registPlaySkillWork
    guard.install(cls,function(text) logs[#logs+1]=text end)
    local component=setmetatable({entity={id='caster',isMySide=function() return true end}}, {__index=cls})
    local function effect(damage,shown,kind,target)
        local item={effectType=kind or 2,targetId=target or 'enemy',
            hurtInfo={damage=damage,client_floatNum=shown or 0},
            isDone=function(self) return self.done==true end}
        return item
    end
    local function step(effects,id) return {actType=1,actId=id or 306621511,fromId='caster',actEffect=effects} end
    local function observe(data,item)
        return hit._playDefHit({fightStepData=data},targets[item.targetId],item)
    end
    return {cls=cls,original=original,component=component,effect=effect,step=step,observe=observe,
        calls=calls,logs=logs,afterCalls=function() return afterCalls end,nativeHits=function() return nativeHits end}
end

function test_qte_float_fills_a_consumed_zero_ratio_hit_without_replaying_damage(guard)
    local f=fixture(guard);local effect=f.effect(1000,0);local step=f.step({effect})
    local work=f.component:registPlaySkillWork(step.actId,step,'preserved')
    local a,b,c=f.observe(step,effect);assert(a=='native-hit' and b==nil and c==42)
    assert(f.nativeHits()==1 and #f.calls==0)
    local a,b,c=work:afterPlayTimeline('native-return')
    assert(a=='native-return' and b==nil and c==99 and work.argument=='preserved')
    assert(#f.calls==1 and f.calls[1][3]==1000 and effect.hurtInfo.client_floatNum==1000)
    assert(f.nativeHits()==1 and #f.logs==1)
end

function test_qte_float_only_adds_the_remainder_once(guard)
    local f=fixture(guard);local effect=f.effect(1000,400);local step=f.step({effect})
    local work=f.component:registPlaySkillWork(step.actId,step)
    f.observe(step,effect);work:afterPlayTimeline();work:afterPlayTimeline()
    assert(#f.calls==1 and f.calls[1][3]==600 and f.afterCalls()==2)
end

function test_qte_float_leaves_complete_native_floats_unchanged(guard)
    local f=fixture(guard);local effect=f.effect(1000,1000);local step=f.step({effect})
    local work=f.component:registPlaySkillWork(step.actId,step)
    f.observe(step,effect);work:afterPlayTimeline()
    assert(#f.calls==0 and #f.logs==0 and f.nativeHits()==1)
end

function test_qte_float_preserves_crit_restraint_and_each_target(guard)
    local f=fixture(guard)
    local first,second,zero,friend=f.effect(1000,0,3),f.effect(400,0),f.effect(0,0),f.effect(900,0,2,'friend')
    first.hurtInfo.careerRestraint=true
    local step=f.step({first,second,zero,friend},31551153)
    local work=f.component:registPlaySkillWork(step.actId,step)
    for _,effect in ipairs(step.actEffect) do f.observe(step,effect) end
    work:afterPlayTimeline()
    assert(#f.calls==2 and f.calls[1][2]==13 and f.calls[1][3]==1000 and f.calls[2][3]==400)
end

function test_qte_float_does_not_touch_ordinary_fake_editor_or_other_actors(guard)
    local f=fixture(guard)
    for _,kind in ipairs({'ordinary','fake','editor','other'}) do
        local effect=f.effect(1000,0);local step=f.step({effect},kind=='ordinary' and 30480221 or 306621511)
        if kind=='fake' then step.isFakeStep=true end
        if kind=='editor' then step.editorPlaySkill=true end
        if kind=='other' then step.fromId='other' end
        local work=f.component:registPlaySkillWork(step.actId,step)
        f.observe(step,effect);work:afterPlayTimeline()
    end
    assert(#f.calls==0)
end

function test_qte_float_ignores_unconsumed_unobserved_and_disposed_hits(guard)
    local f=fixture(guard)
    for _,kind in ipairs({'unconsumed','unobserved','disposed','finished'}) do
        local effect=f.effect(1000,0);local step=f.step({effect})
        local work=f.component:registPlaySkillWork(step.actId,step)
        if kind~='unobserved' then f.observe(step,effect) end
        if kind=='unconsumed' then effect.done=false end
        if kind=='disposed' then work.IS_DISPOSED=true end
        if kind=='finished' then work.WORK_IS_FINISHED=true end
        work:afterPlayTimeline()
    end
    assert(#f.calls==0)
end

function test_qte_float_installation_is_idempotent_and_missing_config_can_load_later(guard)
    local f=fixture(guard);local wrapped=f.cls.registPlaySkillWork
    guard.install(f.cls);assert(f.cls.registPlaySkillWork==wrapped)
    local config=lua_fight_qte_skillgroup;lua_fight_qte_skillgroup=nil
    local effect=f.effect(1000,0);local step=f.step({effect})
    local work=f.component:registPlaySkillWork(step.actId,step);f.observe(step,effect);work:afterPlayTimeline()
    assert(#f.calls==0)
    lua_fight_qte_skillgroup=config
    work=f.component:registPlaySkillWork(step.actId,step);f.observe(step,effect);work:afterPlayTimeline()
    assert(#f.calls==1)
end

function test_qte_float_missing_target_does_not_interrupt_native_cleanup(guard)
    local f=fixture(guard);local effect=f.effect(1000,0,2,'absent');local step=f.step({effect})
    local work=f.component:registPlaySkillWork(step.actId,step);f.observe(step,effect)
    assert(work:afterPlayTimeline('complete')=='complete' and f.afterCalls()==1 and #f.calls==0)
end
