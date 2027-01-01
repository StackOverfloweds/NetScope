/// Not read yet: the version is not exposed by a documented, unprivileged API that is already in use.
pub fn os_name() -> Option<String> {
    None
}

pub fn hostname() -> Option<String> {
    std::env::var("COMPUTERNAME").ok()
}
