//! Inventory filtering and sorting shared with the WinUI `MachineQuery` contract.

use crate::backend::{Guest, Kind};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum TypeFilter {
    #[default]
    All,
    Vm,
    Lxc,
}

impl TypeFilter {
    pub fn from_kind(kind: Option<Kind>) -> Self {
        match kind {
            None => Self::All,
            Some(Kind::Vm) => Self::Vm,
            Some(Kind::Container) => Self::Lxc,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum StatusFilter {
    #[default]
    Any,
    Running,
    Stopped,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    #[default]
    Name,
    Vmid,
    Cpu,
    Memory,
    Status,
    Uptime,
}

impl Sort {
    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Vmid => "VMID",
            Self::Cpu => "CPU",
            Self::Memory => "Memory",
            Self::Status => "Status",
            Self::Uptime => "Uptime",
        }
    }

    pub fn all() -> [Self; 6] {
        [
            Self::Name,
            Self::Vmid,
            Self::Cpu,
            Self::Memory,
            Self::Status,
            Self::Uptime,
        ]
    }
}

/// Filter and sort guests with the same indexes as C# `MachineQuery.Apply`.
pub fn apply<'a>(
    source: impl IntoIterator<Item = &'a Guest>,
    search: &str,
    type_filter: TypeFilter,
    status_filter: StatusFilter,
    sort: Sort,
) -> Vec<&'a Guest> {
    let query = search.trim();
    let mut guests: Vec<_> = source
        .into_iter()
        .filter(|guest| type_matches(guest, type_filter))
        .filter(|guest| status_matches(guest, status_filter))
        .filter(|guest| query.is_empty() || matches_search(guest, query))
        .collect();
    sort_guests(&mut guests, sort);
    guests
}

fn type_matches(guest: &Guest, filter: TypeFilter) -> bool {
    match filter {
        TypeFilter::All => true,
        TypeFilter::Vm => guest.key.kind == Kind::Vm,
        TypeFilter::Lxc => guest.key.kind == Kind::Container,
    }
}

fn status_matches(guest: &Guest, filter: StatusFilter) -> bool {
    match filter {
        StatusFilter::Any => true,
        StatusFilter::Running => guest.status == "running",
        StatusFilter::Stopped => guest.status == "stopped",
    }
}

fn matches_search(guest: &Guest, query: &str) -> bool {
    contains_ignore_case(&guest.name, query)
        || guest.key.id.to_string().contains(query)
        || contains_ignore_case(&guest.node, query)
        || contains_ignore_case(&guest.server, query)
        || guest
            .tags()
            .any(|tag| contains_ignore_case(tag, query))
}

fn contains_ignore_case(haystack: &str, needle: &str) -> bool {
    let needle = needle.to_uppercase();
    if needle.is_empty() {
        return true;
    }
    haystack.to_uppercase().contains(&needle)
}

fn sort_guests(guests: &mut [&Guest], sort: Sort) {
    match sort {
        Sort::Vmid => guests.sort_by_key(|guest| guest.key.id),
        Sort::Cpu => guests.sort_by(|a, b| {
            compare_f64(b.cpu, a.cpu).then_with(|| compare_name(a, b))
        }),
        Sort::Memory => guests.sort_by(|a, b| {
            compare_f64(b.mem_percent(), a.mem_percent()).then_with(|| compare_name(a, b))
        }),
        Sort::Status => guests.sort_by(|a, b| a.status.cmp(&b.status).then_with(|| compare_name(a, b))),
        Sort::Uptime => guests.sort_by(|a, b| b.uptime.cmp(&a.uptime).then_with(|| compare_name(a, b))),
        Sort::Name => guests.sort_by(|a, b| compare_name(a, b)),
    }
}

fn compare_name(a: &Guest, b: &Guest) -> std::cmp::Ordering {
    a.name.to_uppercase().cmp(&b.name.to_uppercase())
}

fn compare_f64(a: f64, b: f64) -> std::cmp::Ordering {
    a.partial_cmp(&b)
        .unwrap_or_else(|| b.is_nan().cmp(&a.is_nan()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::GuestKey;

    fn guest(
        id: u64,
        name: &str,
        kind: Kind,
        status: &str,
        node: &str,
        server: &str,
        tags: &str,
        cpu: f64,
        mem: u64,
        maxmem: u64,
        uptime: u64,
    ) -> Guest {
        Guest {
            key: GuestKey { kind, id },
            node: node.into(),
            name: name.into(),
            status: status.into(),
            server: server.into(),
            cpu,
            mem,
            maxmem,
            uptime,
            tags: tags.into(),
        }
    }

    fn fixtures() -> [Guest; 3] {
        [
            guest(
                101,
                "Web",
                Kind::Vm,
                "running",
                "pve1",
                "alpha",
                "prod; frontend",
                0.8,
                50,
                100,
                300,
            ),
            guest(
                102,
                "Database",
                Kind::Container,
                "stopped",
                "pve2",
                "beta",
                "prod; storage",
                0.0,
                0,
                0,
                0,
            ),
            guest(
                103,
                "Agent",
                Kind::Container,
                "paused",
                "pve1",
                "alpha",
                "",
                0.1,
                80,
                100,
                600,
            ),
        ]
    }

    fn ids(guests: &[&Guest]) -> Vec<u64> {
        guests.iter().map(|guest| guest.key.id).collect()
    }

    #[test]
    fn search_matches_name_id_node_server_and_tags() {
        let machines = fixtures();
        for (search, id) in [
            (" WEB ", 101),
            ("102", 102),
            ("PVE2", 102),
            ("BETA", 102),
            ("FRONTEND", 101),
        ] {
            let matched = apply(
                &machines,
                search,
                TypeFilter::All,
                StatusFilter::Any,
                Sort::Name,
            );
            assert_eq!(ids(&matched), [id]);
        }
    }

    #[test]
    fn filters_combine_and_paused_does_not_count_as_stopped() {
        let machines = fixtures();
        assert_eq!(
            ids(&apply(
                &machines,
                "prod",
                TypeFilter::Lxc,
                StatusFilter::Stopped,
                Sort::Name
            )),
            [102]
        );
        assert!(
            apply(
                &machines,
                "",
                TypeFilter::Vm,
                StatusFilter::Stopped,
                Sort::Name
            )
            .is_empty()
        );
        assert_eq!(
            ids(&apply(
                &machines,
                "",
                TypeFilter::All,
                StatusFilter::Running,
                Sort::Name
            )),
            [101]
        );
    }

    #[test]
    fn sort_orders_match_dashboard_options() {
        let machines = fixtures();
        for (sort, expected) in [
            (Sort::Name, [103, 102, 101]),
            (Sort::Vmid, [101, 102, 103]),
            (Sort::Cpu, [101, 103, 102]),
            (Sort::Memory, [103, 101, 102]),
            (Sort::Status, [103, 101, 102]),
            (Sort::Uptime, [103, 101, 102]),
        ] {
            assert_eq!(
                ids(&apply(
                    &machines,
                    "",
                    TypeFilter::All,
                    StatusFilter::Any,
                    sort
                )),
                expected
            );
        }
    }

    #[test]
    fn clearing_filters_restores_all_machines_without_mutating_input() {
        let machines = fixtures();
        assert!(
            apply(
                &machines,
                "no-match",
                TypeFilter::Lxc,
                StatusFilter::Running,
                Sort::Name
            )
            .is_empty()
        );
        assert_eq!(
            apply(
                &machines,
                "",
                TypeFilter::All,
                StatusFilter::Any,
                Sort::Name
            )
            .len(),
            3
        );
        assert_eq!(machines[0].key.id, 101);
    }
}
