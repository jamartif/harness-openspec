//! Enlaces web para ver la rama y abrir la pull request en el servicio.

use serde::{Deserialize, Serialize};

use crate::push::strip_credentials;

/// Enlaces a la rama y a la página para crear la pull request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebLinks {
    pub branch: String,
    pub pull_request: String,
}

fn encode(value: &str, keep_slash: bool, preserve_percent: bool) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let bytes = value.as_bytes();
    let mut out = String::with_capacity(value.len());
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if preserve_percent
            && byte == b'%'
            && index + 2 < bytes.len()
            && bytes[index + 1].is_ascii_hexdigit()
            && bytes[index + 2].is_ascii_hexdigit()
        {
            out.push('%');
            out.push(bytes[index + 1] as char);
            out.push(bytes[index + 2] as char);
            index += 3;
            continue;
        }
        if byte == b'/' && keep_slash {
            out.push('/');
            index += 1;
            continue;
        }
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(byte as char);
            index += 1;
            continue;
        }
        out.push('%');
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
        index += 1;
    }
    out
}

fn encode_segment(value: &str) -> String {
    encode(value, false, true)
}

fn encode_path(value: &str) -> String {
    encode(value, true, false)
}

fn encode_query(value: &str) -> String {
    encode(value, false, false)
}

pub(crate) fn parse_remote(url: &str) -> Option<(String, String)> {
    let clean = strip_credentials(url.trim());
    let (host, path) = if let Some(rest) = clean.strip_prefix("https://") {
        let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
        (authority.to_owned(), path.to_owned())
    } else if let Some(rest) = clean.strip_prefix("ssh://") {
        let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
        (authority.to_owned(), path.to_owned())
    } else if !clean.contains("://") {
        let (left, path) = clean.split_once(':')?;
        if left.contains('/') {
            return None;
        }
        let host = left.rsplit_once('@').map(|(_, host)| host).unwrap_or(left);
        (host.to_owned(), path.to_owned())
    } else {
        return None;
    };
    if host.is_empty() || host.contains(':') || host.contains('@') {
        return None;
    }
    let path = path.trim_matches('/').trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let path = path.trim_matches('/');
    if path.is_empty() {
        return None;
    }
    Some((host, path.to_owned()))
}

pub(crate) fn components(path: &str) -> Vec<&str> {
    path.split('/').filter(|part| !part.is_empty()).collect()
}

fn azure_links(org: &str, project: &str, repo: &str, branch: &str, base: &str) -> WebLinks {
    let org = encode_segment(org);
    let project = encode_segment(project);
    let repo = encode_segment(repo);
    let base_url = format!("https://dev.azure.com/{org}/{project}/_git/{repo}");
    WebLinks {
        branch: format!("{base_url}?version=GB{}", encode_query(branch)),
        pull_request: format!(
            "{base_url}/pullrequestcreate?sourceRef={}&targetRef={}",
            encode_query(branch),
            encode_query(base)
        ),
    }
}

/// Calcula los enlaces de rama y pull request para los servicios admitidos.
pub fn web_links(url: &str, branch: &str, base: &str) -> Option<WebLinks> {
    let (raw_host, path) = parse_remote(url)?;
    let host = raw_host.to_ascii_lowercase();
    let parts = components(&path);
    match host.as_str() {
        "github.com" => {
            if parts.len() != 2 {
                return None;
            }
            let owner = encode_segment(parts[0]);
            let repo = encode_segment(parts[1]);
            Some(WebLinks {
                branch: format!(
                    "https://github.com/{owner}/{repo}/tree/{}",
                    encode_path(branch)
                ),
                pull_request: format!(
                    "https://github.com/{owner}/{repo}/compare/{}...{}?expand=1",
                    encode_path(base),
                    encode_path(branch)
                ),
            })
        }
        "gitlab.com" => {
            if parts.len() < 2 {
                return None;
            }
            let repo_path = parts
                .iter()
                .map(|part| encode_segment(part))
                .collect::<Vec<_>>()
                .join("/");
            Some(WebLinks {
                branch: format!(
                    "https://gitlab.com/{repo_path}/-/tree/{}",
                    encode_path(branch)
                ),
                pull_request: format!(
                    "https://gitlab.com/{repo_path}/-/merge_requests/new?merge_request[source_branch]={}&merge_request[target_branch]={}",
                    encode_query(branch),
                    encode_query(base)
                ),
            })
        }
        "dev.azure.com" => {
            if parts.len() != 4 || parts[2] != "_git" {
                return None;
            }
            Some(azure_links(parts[0], parts[1], parts[3], branch, base))
        }
        "ssh.dev.azure.com" => {
            if parts.len() != 4 || parts[0] != "v3" {
                return None;
            }
            Some(azure_links(parts[1], parts[2], parts[3], branch, base))
        }
        _ => {
            let org = raw_host.strip_suffix(".visualstudio.com")?;
            if org.is_empty() || org.contains('.') {
                return None;
            }
            if parts.len() != 3 || parts[1] != "_git" {
                return None;
            }
            Some(azure_links(org, parts[0], parts[2], branch, base))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn links(url: &str, branch: &str, base: &str) -> Option<(String, String)> {
        web_links(url, branch, base).map(|links| (links.branch, links.pull_request))
    }

    #[test]
    fn tabla_de_enlaces() {
        assert_eq!(
            links("https://github.com/O/R.git", "feat/x", "main"),
            Some((
                "https://github.com/O/R/tree/feat/x".to_owned(),
                "https://github.com/O/R/compare/main...feat/x?expand=1".to_owned()
            ))
        );
        assert_eq!(
            links("git@github.com:O/R.git", "feat/x", "main"),
            links("ssh://git@github.com/O/R", "feat/x", "main")
        );
        assert_eq!(
            links("https://gitlab.com/G/sub/R.git", "feat/x", "main"),
            Some((
                "https://gitlab.com/G/sub/R/-/tree/feat/x".to_owned(),
                "https://gitlab.com/G/sub/R/-/merge_requests/new?merge_request[source_branch]=feat%2Fx&merge_request[target_branch]=main".to_owned()
            ))
        );
        assert_eq!(
            links("https://dev.azure.com/ORG/PROY/_git/R", "feat x", "main"),
            Some((
                "https://dev.azure.com/ORG/PROY/_git/R?version=GBfeat%20x".to_owned(),
                "https://dev.azure.com/ORG/PROY/_git/R/pullrequestcreate?sourceRef=feat%20x&targetRef=main".to_owned()
            ))
        );
        assert_eq!(
            links("git@ssh.dev.azure.com:v3/ORG/PROY/R", "feat/x", "main"),
            links("https://dev.azure.com/ORG/PROY/_git/R", "feat/x", "main")
        );
        assert_eq!(
            links("ssh.dev.azure.com:v3/ORG/PROY/R", "feat/x", "main"),
            links("https://dev.azure.com/ORG/PROY/_git/R", "feat/x", "main")
        );
        assert_eq!(
            links("https://ORG.visualstudio.com/PROY/_git/R", "feat/x", "main"),
            links("https://dev.azure.com/ORG/PROY/_git/R", "feat/x", "main")
        );
        assert_eq!(
            links("https://github.com/O/R", "a/b c#d", "base/ñ"),
            Some((
                "https://github.com/O/R/tree/a/b%20c%23d".to_owned(),
                "https://github.com/O/R/compare/base/ñ...a/b%20c%23d?expand=1"
                    .to_owned()
                    .replace("ñ", "%C3%B1")
            ))
        );
    }

    #[test]
    fn azure_no_codifica_dos_veces_y_codifica_la_consulta() {
        let links = links(
            "https://dev.azure.com/Mi%20Org/Mi%20Proy/_git/Mi%20Repo",
            "rama con espacio/x",
            "main",
        )
        .unwrap();
        assert_eq!(
            links.0,
            "https://dev.azure.com/Mi%20Org/Mi%20Proy/_git/Mi%20Repo?version=GBrama%20con%20espacio%2Fx"
        );
        assert_eq!(
            links.1,
            "https://dev.azure.com/Mi%20Org/Mi%20Proy/_git/Mi%20Repo/pullrequestcreate?sourceRef=rama%20con%20espacio%2Fx&targetRef=main"
        );
        let vs = self::links(
            "https://Mi%20Org.visualstudio.com/Mi%20Proy/_git/Mi%20Repo",
            "x",
            "main",
        )
        .unwrap();
        assert!(vs
            .0
            .starts_with("https://dev.azure.com/Mi%20Org/Mi%20Proy/_git/Mi%20Repo?"));
    }

    #[test]
    fn hosts_parecidos_o_no_admitidos_dan_none() {
        for url in [
            "https://github.com.evil.io/O/R",
            "https://notgithub.com/O/R",
            "https://gitlab.com.evil.io/G/R",
            "https://notgitlab.com/G/R",
            "https://dev.azure.com.evil/ORG/PROY/_git/R",
            "https://org.visualstudio.com.evil/PROY/_git/R",
            "http://github.com/O/R",
            "https://example.com/O/R",
            "https://github.com/O",
            "https://github.com/O/R/extra",
            "https://gitlab.com/solo",
            "https://dev.azure.com/ORG/PROY/R",
            "https://org.sub.visualstudio.com/PROY/_git/R",
            "file:///tmp/repo.git",
            "/tmp/repo.git",
        ] {
            assert_eq!(links(url, "x", "main"), None, "{url}");
        }
    }

    #[test]
    fn credenciales_en_la_direccion_no_aparecen_en_los_enlaces() {
        let links = links(
            "https://usuario:secreto@github.com/O/R.git",
            "feat/x",
            "main",
        )
        .unwrap();
        assert!(!links.0.contains("usuario"));
        assert!(!links.0.contains("secreto"));
        assert!(!links.1.contains("usuario"));
        assert!(!links.1.contains("secreto"));
        assert_eq!(links.0, "https://github.com/O/R/tree/feat/x");
    }
}
