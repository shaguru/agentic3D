//! Native acceptance fixture for the compact agent scene snapshot.
//!
//! The fixture intentionally calls the same JSON-RPC handler used by the
//! loopback bridge.  This keeps the smoke path useful for agents while still
//! exercising a committed native document and the real viewport shell.
use crate::EzeeApp;
use ezee_core::{protocol, Command};
use serde_json::{json, Value};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

fn request(scene: &mut ezee_core::Scene, method: &str, params: Value) -> Result<Value> {
    let line = json!({"jsonrpc":"2.0","id":1,"method":method,"params":params});
    let response = serde_json::to_value(protocol::handle_line(scene, &line.to_string()))?;
    if let Some(error) = response.get("error") {
        return Err(format!("{method} failed: {error}").into());
    }
    Ok(response.get("result").cloned().unwrap_or(Value::Null))
}

impl EzeeApp {
    /// Build a small committed scene, exercise compact summary and wireframe
    /// reads through the production protocol, and write a machine-readable
    /// report beside the native smoke capture.  Reads must not change revision,
    /// digest, selection, or command history.
    pub(crate) fn smoke_agent_snapshot(&mut self) -> Result<()> {
        self.cancel_operation();
        self.scene = ezee_core::Scene::default();
        self.execute(Command::CreateCube {
            name: "Agent snapshot fixture".into(),
            size: 2.0,
        });
        let object_id = self
            .scene
            .selection()
            .active_object
            .ok_or("agent snapshot fixture has no active object")?;
        self.execute(Command::Transform {
            object_id,
            transform: ezee_core::Transform {
                translation: [0.5, -0.25, 0.75],
                ..Default::default()
            },
        });
        let before = self.scene.summary()?;
        let history_before = serde_json::to_value(self.scene.command_log_file()?)?;
        let summary = request(
            &mut self.scene,
            "scene.summary",
            json!({"target":"viewport","max_objects":8}),
        )?;
        let snapshot = request(
            &mut self.scene,
            "scene.snapshot",
            json!({"target":"viewport","max_objects":8,"max_vertices":128,"max_edges":256}),
        )?;
        if self.scene.summary()? != before
            || serde_json::to_value(self.scene.command_log_file()?)? != history_before
        {
            return Err("agent snapshot reads changed committed native state".into());
        }
        if summary["object_count"] != 1
            || snapshot["summary"]["object_count"] != 1
            || snapshot["wireframes"].as_array().is_none()
            || snapshot["wireframes"][0]["object_id"] != json!(object_id)
            || snapshot["wireframes"][0]["vertices"]
                .as_array()
                .is_none_or(|v| v.len() != 8)
            || snapshot["wireframes"][0]["edges"]
                .as_array()
                .is_none_or(|v| v.len() != 12)
            || snapshot["summary"]["bounds"]
                != json!({"min":[-0.5,-1.25,-0.25],"max":[1.5,0.75,1.75]})
            || snapshot["truncated"] != json!(false)
        {
            return Err("agent snapshot fixture returned incomplete cube wireframe".into());
        }
        let capture = self
            .options
            .smoke
            .as_ref()
            .ok_or("agent snapshot smoke requires a capture path")?;
        let report_path = capture.with_extension("snapshot.json");
        if let Some(parent) = report_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(
            &report_path,
            serde_json::to_vec_pretty(&json!({
                "schema_version": 1,
                "fixture": "agent-snapshot-cube",
                "project_id": self.scene.project_id,
                "revision": self.scene.revision,
                "digest": self.scene.digest()?,
                "summary": summary,
                "snapshot": snapshot,
                "reads_preserved_revision_and_history": true,
                "native_os_input": false
            }))?,
        )?;
        self.status =
            "Agent snapshot smoke: compact summary and wireframe preserved committed state".into();
        self.mode = crate::interaction::SelectionMode::Object;
        self.sync_draft();
        self.frame_all();
        eprintln!("EZEE agent snapshot report: {}", report_path.display());
        Ok(())
    }
}
