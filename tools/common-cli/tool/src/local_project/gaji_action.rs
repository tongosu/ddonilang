use super::*;

// The linker supplies module identities, never names as typed at a call site.
// A branch is the verified vendor root, even when imported under another name.
pub(super) struct Connected<'a> {
    owners: BTreeMap<&'a str, &'a str>,
    branches: BTreeSet<&'a str>,
}

impl<'a> Connected<'a> {
    pub(super) fn from_graph(
        graph: &'a LocalProjectGraph, directives: &'a BTreeMap<String, ProjectModuleDirectives>,
    ) -> Self {
        let mut pending: Vec<&str> = graph.module_paths.iter()
            .filter(|(_, path)| *path == &graph.entry_path)
            .map(|(module, _)| module.as_str()).collect();
        let mut owners = BTreeMap::new();
        let mut branches = BTreeSet::new();
        while let Some(module) = pending.pop() {
            if owners.contains_key(module) { continue; }
            let Some(head) = graph.module_paths.get(module) else { continue; };
            let owner = match graph.gaji_aliases.get(module) {
                Some(root) => { branches.insert(root.as_str()); root.as_str() }
                None => head.as_str(),
            };
            owners.insert(module, owner);
            if let Some(directive) = directives.get(module) {
                pending.extend(directive.imports.iter().map(|row| row.source.as_str()));
            }
        }
        Self { owners, branches }
    }

    pub(super) fn multiple(&self) -> bool { self.branches.len() > 1 }

    // A claim covers the entire group. An action grant covers only a resolved
    // requester, target and callable. Observations never require a grant.
    pub(super) fn check(
        &self, claims: &[Claim<'_>], grants: &[Action<'_>], requests: &[Action<'_>],
    ) -> Result<(), LocalProjectError> {
        if !self.multiple() { return Ok(()); }
        let known = |owner: &str| self.owners.values().any(|known| *known == owner);
        let mut assigned = BTreeMap::new();
        let mut members = BTreeMap::new();
        for claim in claims {
            if !known(claim.owner) || claim.group.is_empty() || claim.members.is_empty()
                || claim.members.iter().any(|name| name.is_empty()) {
                return Err(LocalProjectError::new("E_GAJI_CLAIM_INVALID", "연결된 담당과 함께 바꿀 값을 확인하세요."));
            }
            if assigned.insert(claim.group, claim.owner).is_some_and(|old| old != claim.owner)
                || claim.members.iter().any(|name| {
                    members.insert(*name, claim.group).is_some_and(|old| old != claim.group)
                }) {
                return Err(LocalProjectError::new("E_GAJI_STATE_OWNER_CONFLICT",
                    format!("{} 묶음을 두 곳에서 맡거나 같은 값을 다른 묶음에 넣었습니다. 담당을 하나로 정하세요.", claim.group)));
            }
        }
        for action in grants.iter().chain(requests) {
            if !known(action.requester) || !known(action.target) || action.name.is_empty() {
                return Err(LocalProjectError::new("E_GAJI_ACTION_UNBOUND", "실제로 이어진 가지와 행동을 확인하세요."));
            }
        }
        for request in requests {
            if request.requester != request.target && !grants.contains(request) {
                return Err(LocalProjectError::new("E_GAJI_ACTION_NOT_GRANTED",
                    format!("{}에서 {}의 {} 행동을 부탁할 허락이 없습니다. 보기만 하거나 이 행동을 따로 허락하세요.",
                        request.requester, request.target, request.name)));
            }
        }
        Ok(())
    }

    pub(super) fn check_call(
        &self, module: &str, origin: &str, name: &str,
    ) -> Result<(), LocalProjectError> {
        if !self.multiple() || !self.owners.contains_key(module) { return Ok(()); }
        let target = self.owners.get(origin).ok_or_else(|| LocalProjectError::new(
            "E_GAJI_ACTION_UNBOUND", "행동을 맡은 모듬을 확인할 수 없습니다."))?;
        if !self.branches.contains(*target) { return Ok(()); }
        self.check(&[], &[], &[Action { requester: self.owners[module], target: *target, name }])
    }
}

pub(super) struct Claim<'a> {
    group: &'a str,
    owner: &'a str,
    members: &'a [&'a str],
}

#[derive(PartialEq)]
pub(super) struct Action<'a> {
    requester: &'a str,
    target: &'a str,
    name: &'a str,
}

#[cfg(test)]
mod tests {
    use super::*;
    fn connected() -> Connected<'static> {
        Connected {
            owners: BTreeMap::from([("앱","app/main.ddn"), ("배","vendor/boat"),
                ("놀이","vendor/game"), ("다른이름","vendor/game")]),
            branches: BTreeSet::from(["vendor/boat","vendor/game"]),
        }
    }

    #[test]
    fn unused_installs_and_two_aliases_of_one_branch_do_not_enable_the_gate() {
        let mut graph = LocalProjectGraph {
            schema: PROJECT_GRAPH_SCHEMA, project_name: "시험".into(), root_path: "뿌리.ddn".into(),
            entry_path: "app/main.ddn".into(), targets: BTreeMap::new(),
            module_paths: BTreeMap::from([("앱".into(),"app/main.ddn".into()),
                ("배".into(),"vendor/boat/a.ddn".into()), ("물".into(),"vendor/boat/a.ddn".into()),
                ("놀이".into(),"vendor/game/a.ddn".into())]),
            gaji_aliases: BTreeMap::from([("배".into(),"vendor/boat".into()),
                ("물".into(),"vendor/boat".into()), ("놀이".into(),"vendor/game".into())]),
            module_sources: BTreeMap::new(), start_definition: None, file_count: 0,
            files: vec![], project_graph_sha256: String::new(), diagnostics: vec![],
        };
        let imports = |names: &[&str]| ProjectModuleDirectives {
            imports: names.iter().map(|name| ParsedImport { alias: "별칭".into(), source: (*name).into() }).collect(),
            exports: vec![], typed_current: true,
        };
        let mut directives = BTreeMap::from([("앱".into(),imports(&["배","물"]))]);
        assert!(!Connected::from_graph(&graph, &directives).multiple());
        directives.insert("배".into(), imports(&["놀이"]));
        let scope = Connected::from_graph(&graph, &directives);
        assert!(scope.multiple());
        assert_eq!(scope.check_call("앱","놀이","정지").unwrap_err().code, "E_GAJI_ACTION_NOT_GRANTED");
        graph.gaji_aliases.clear();
        assert!(!Connected::from_graph(&graph, &directives).multiple());
    }

    #[test]
    fn no_grant_by_alias_or_by_a_different_action() {
        let scope = connected();
        let stop = Action { requester:"vendor/game", target:"vendor/boat", name:"정지" };
        let accelerate = Action { requester:"vendor/game", target:"vendor/boat", name:"가속" };
        assert!(scope.check(&[], &[], &[]).is_ok());
        assert_eq!(scope.check_call("다른이름", "배", "정지").unwrap_err().code, "E_GAJI_ACTION_NOT_GRANTED");
        assert!(scope.check(&[], std::slice::from_ref(&stop), std::slice::from_ref(&stop)).is_ok());
        assert_eq!(scope.check(&[], &[stop], &[accelerate]).unwrap_err().code, "E_GAJI_ACTION_NOT_GRANTED");
        assert!(scope.check_call("놀이", "다른이름", "정지").is_ok());
        assert!(scope.check_call("미연결", "배", "정지").is_ok());
        assert!(scope.check_call("앱", "배", "정지").is_err());
    }

    #[test]
    fn one_owner_for_the_whole_group_before_any_request() {
        let mut scope = connected();
        let motion = Claim { group:"운동", owner:"vendor/boat", members:&["위치","속도"] };
        let score = Claim { group:"점수", owner:"vendor/game", members:&["점수"] };
        assert!(scope.check(&[motion, score], &[], &[]).is_ok());
        let motion = Claim { group:"운동", owner:"vendor/boat", members:&["위치","속도"] };
        let other = Claim { group:"운동", owner:"vendor/game", members:&["속도"] };
        assert_eq!(scope.check(&[motion, other], &[], &[]).unwrap_err().code, "E_GAJI_STATE_OWNER_CONFLICT");
        let motion = Claim { group:"운동", owner:"vendor/boat", members:&["위치","속도"] };
        let other = Claim { group:"다른 묶음", owner:"vendor/game", members:&["속도"] };
        assert_eq!(scope.check(&[motion, other], &[], &[]).unwrap_err().code, "E_GAJI_STATE_OWNER_CONFLICT");
        scope.branches.remove("vendor/game");
        assert!(scope.check_call("앱", "배", "정지").is_ok());
    }
}
