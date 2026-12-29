use super::*;

pub(super) fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .http_status_as_error(false)
        .max_redirects(2)
        .build()
        .into()
}

pub(super) fn execute(
    agent: &ureq::Agent,
    method: Method,
    url: &str,
    headers: &BTreeMap<String, String>,
    body: Option<&str>,
    body_bytes: Option<&[u8]>,
) -> Result<(u16, Option<String>, String), String> {
    let payload: &[u8] = body_bytes.unwrap_or_else(|| body.unwrap_or("").as_bytes());
    let mut response = match method {
        Method::Get => {
            let mut builder = agent.get(url);
            for (name, value) in headers {
                builder = builder.header(name, value);
            }
            builder.call()
        }
        Method::Delete => {
            let mut builder = agent.delete(url);
            for (name, value) in headers {
                builder = builder.header(name, value);
            }
            if payload.is_empty() {
                builder.call()
            } else {
                // Device revocation sends its signed payload in a DELETE body.
                builder.force_send_body().send(payload)
            }
        }
        Method::Post => {
            let mut builder = agent.post(url);
            for (name, value) in headers {
                builder = builder.header(name, value);
            }
            builder.send(payload)
        }
        Method::Put => {
            let mut builder = agent.put(url);
            for (name, value) in headers {
                builder = builder.header(name, value);
            }
            builder.send(payload)
        }
        Method::Patch => {
            let mut builder = agent.patch(url);
            for (name, value) in headers {
                builder = builder.header(name, value);
            }
            builder.send(payload)
        }
    }
    .map_err(|error| error.to_string())?;
    let status = response.status().as_u16();
    let request_id = response
        .headers()
        .get("x-request-id")
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let body = response
        .body_mut()
        .read_to_string()
        .map_err(|error| error.to_string())?;
    Ok((status, request_id, body))
}
