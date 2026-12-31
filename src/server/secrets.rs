//! Finding and copying secrets for the desktop app. The app must never be able
//! to show a secret, so no reply holds one: copying happens in this process.
use crate::{
    clipboard,
    process::Control,
    secrets::{
        self,
        config::Config,
        discover,
        provider::{Detail, Item, Kind, Provider},
        pull::{self, Content},
        tags,
    },
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};

/// Run one operation. The app shows the reason when it fails.
pub(super) fn run(path: &str, body: &Value) -> Value {
    let control = Control::default();
    let cancel = control.clone();
    // The app cancels with SIGTERM. Stop the provider's tool and clean up
    // instead of dying with part of a secret on disk.
    if let Err(error) = ctrlc::set_handler(move || cancel.cancel()) {
        return json!({"error": format!("Cannot install the interrupt handler: {error}")});
    }
    let mut reply = json!({});
    if let Err(error) = operate(path, body, control, &mut reply) {
        reply["error"] = json!(format!("{error:#}"));
    }
    reply
}

/// Fill in `reply` as far as possible, so that a vault that cannot be read
/// still names the other connections.
fn operate(path: &str, body: &Value, control: Control, reply: &mut Value) -> Result<()> {
    let config = Config::open()?;
    if path == "/v1/secrets/list" {
        reply["connections"] = json!(config.connections.keys().collect::<Vec<_>>());
        if config.connections.is_empty() {
            return Ok(());
        }
    }
    let wanted = body["connection"].as_str().filter(|id| !id.is_empty());
    let (id, connection) = config.select(wanted)?;
    reply["connection"] = json!(id);
    reply["provider"] = json!(secrets::definition(connection)?.display_name);
    let vault = secrets::open(connection, control.clone())?;
    let vault = vault.as_ref();
    if path == "/v1/secrets/list" {
        let items: Vec<Value> = discover(vault, &[])?.iter().map(summary).collect();
        reply["items"] = json!(items);
        return Ok(());
    }
    let id = body["id"].as_str().context("Missing item")?;
    reply["id"] = json!(id);
    let detail = find(vault, id)?;
    match path {
        "/v1/secrets/fields" => reply["fields"] = fields(&detail),
        "/v1/secrets/copy" => {
            clipboard::leave_secret(&read(vault, &detail, body["field"].as_str())?)?;
        }
        "/v1/secrets/open" => secrets::open_link(&vault.item_link(id)?, &control)?,
        _ => anyhow::bail!("Unknown operation"),
    }
    Ok(())
}

/// An item that Sensei may use, as the other commands do.
fn find(vault: &dyn Provider, id: &str) -> Result<Detail> {
    let detail = vault.get_item(id)?;
    ensure!(
        tags::discoverable(&detail.item.tags),
        "This item no longer has a {}/ tag",
        tags::ROOT
    );
    Ok(detail)
}

fn summary(item: &Item) -> Value {
    let kind = secrets::type_label(item);
    json!({
        "id": item.id,
        "title": item.title,
        "type": kind,
        "labels": secrets::labels(item).join(", "),
        "source": secrets::source(item),
        "host": secrets::host(item),
        "date": item.updated.or(item.created).map(|date| super::desktop::local(date.fixed_offset())),
        // What copying offers: the text, one of its fields, or nothing.
        "copy": match item.kind {
            Kind::Note => Some("text"),
            Kind::Document if kind == tags::TYPE_TEXT => Some("text"),
            Kind::Fields => Some("fields"),
            Kind::Document => None,
        },
    })
}

fn fields(detail: &Detail) -> Value {
    detail
        .fields
        .iter()
        .map(|field| json!({"id": field.id, "name": pull::field_name(field)}))
        .collect()
}

fn read(
    vault: &dyn Provider,
    detail: &Detail,
    field: Option<&str>,
) -> Result<zeroize::Zeroizing<String>> {
    let field = match pull::content(detail, false)? {
        Content::Text => None,
        Content::Field => Some(pull::find_field(
            detail,
            field.context("Choose a field to copy")?,
        )?),
        Content::File(_) | Content::Folder(_) => {
            anyhow::bail!("Only text can be copied")
        }
    };
    let mut data = pull::read(vault, detail, field)?;
    ensure!(
        std::str::from_utf8(&data).is_ok(),
        "This item is not text, so it cannot be copied"
    );
    ensure!(!data.is_empty(), "This is empty, so nothing was copied");
    // Reuse the buffer, so that no unwiped copy is left in memory.
    Ok(zeroize::Zeroizing::new(
        String::from_utf8(std::mem::take(&mut *data)).expect("checked above"),
    ))
}
