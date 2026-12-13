//! Declarative contributions. An enabled plugin can offer choices to the creator, but it
//! cannot supply executable Lua, HTML or SQL for insertion into a resource.
use super::package::{key, plain};
use anyhow::{ensure,Result};
use serde::{Deserialize,Serialize};
use std::collections::BTreeSet;

#[derive(Debug,Clone,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Studio {
    api:u32,
    #[serde(default)]
    adapters: Vec<Adapter>,
    #[serde(default)]
    fields: Vec<Field>,
    #[serde(default)]
    actions: Vec<Action>,
    #[serde(default)]
    cases: Vec<Suite>,
}
#[derive(Debug,Clone,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Adapter { id:String,label:String,resource:String,contract:u32 }
#[derive(Debug,Clone,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Field { id:String,label:String,field:String,choices:Vec<Choice> }
#[derive(Debug,Clone,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Choice {label:String,value:String}
#[derive(Debug,Clone,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Action {id:String,label:String,event:String}
#[derive(Debug,Clone,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Suite { id:String,label:String,tests:Vec<String> }

const CASES:&[&str]=&["exact","above","low","role","far","full","sold","duplicate","two","grant","throw","receipt","storage","disconnect","invalid","closed","recovery","forged","retry","queue","talk","enter","outside","pickup","reconnect","lease","expire","make","materials","restore","offer","changed","setup"];
fn ident(v:&str)->bool {
    !v.is_empty() && v.len()<=64 && v.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'-')
}
impl Studio {
    pub fn validate(&self)->Result<()> {
        ensure!(self.api==1,"Unsupported Studio API {}. This build supports Studio API 1.",self.api);
        let total=self.adapters.len()+self.fields.len()+self.actions.len()+self.cases.len();
        ensure!((1..=48).contains(&total),"Declare 1–48 Studio additions.");
        let mut seen=BTreeSet::<String>::new();
        let mut add=|id:&str,label:&str|->Result<()> {
            ensure!(key(id)&&plain(label,90)&&seen.insert(id.to_owned()),"Provide a unique Studio ID and a label for each addition.");
            Ok(())
        };
        for a in &self.adapters {
            add(&a.id,&a.label)?;
            ensure!(a.contract==1&&ident(&a.resource),"Account adapters need contract 1 and one resource name.");
        }
        for f in &self.fields {
            add(&f.id,&f.label)?;
            ensure!(matches!(f.field.as_str(),"item"|"ingredient"|"role"|"model")&&(1..=128).contains(&f.choices.len()),"Choose item, ingredient, role or model and supply 1–128 choices.");
            let mut values=BTreeSet::new();
            for choice in &f.choices {
                ensure!(plain(&choice.label,90)&&ident(&choice.value)&&values.insert(&choice.value),"Use distinct choice values and plain labels.");
            }
        }
        for a in &self.actions {
            add(&a.id,&a.label)?;
            let Some((resource,action))=a.event.split_once(':') else {anyhow::bail!("Use a namespaced client event.")};
            ensure!(ident(resource)&&ident(action)&&!["scout-hmr","__cfx_internal","__cfx_export"].contains(&resource),"Use a resource-specific client event.");
        }
        for suite in &self.cases {
            add(&suite.id,&suite.label)?;
            let mut tests=BTreeSet::new();
            ensure!(!suite.tests.is_empty()&&suite.tests.iter().all(|t|CASES.contains(&t.as_str())&&tests.insert(t)),"Choose distinct, supported Studio tests.");
        }
        Ok(())
    }
}