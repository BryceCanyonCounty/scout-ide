<script setup lang="ts">
import { computed, ref } from 'vue'
import { sqlTables, flowStudioState, type SqlColumn, type SqlTableDef } from './flowModel'
import { drivers } from '@/core/studio/drivers'
import { schemaPlan } from '@/core/studio/database'
const props = defineProps<{ id: string }>()
const table = computed(() => sqlTables.value.find((t) => t.id === props.id))
const snapshot = ref('')
const plan = computed(() => schemaPlan(sqlTables.value, snapshot.value))
function links(col: SqlColumn) {
  return sqlTables.value
    .filter((t) => t.id !== props.id)
    .flatMap((t: SqlTableDef) =>
      t.columns
        .filter(
          (c) =>
            c.type === col.type &&
            (c.index === 'unique' || (c.primary && t.columns.filter((k) => k.primary).length === 1))
        )
        .map((c) => t.name + '.' + c.name)
    )
}
function reference(col: SqlColumn, event: Event) {
  const [table, column] = (event.target as HTMLSelectElement).value.split('.')
  if (!table || !column) delete col.references
  else col.references = { table, column }
}
</script>
<template>
  <section v-if="table" class="schema">
    <details v-if="!table.fromSource">
      <summary>Indexes and linked records</summary>
      <p>
        Use a unique index to reject duplicates. A foreign key requires a matching parent record and prevents
        deleting its parent.
      </p>
      <div v-for="c in table.columns" :key="c.id" class="keys">
        <strong>{{ c.name }}</strong>
        <label
          >Index<select v-model="c.index" :aria-label="'Index on ' + c.name">
            <option :value="undefined">None</option>
            <option value="normal">Lookup</option>
            <option value="unique">Unique</option>
          </select></label
        >
        <label
          >References<select
            :value="c.references ? c.references.table + '.' + c.references.column : ''"
            :aria-label="'Link ' + c.name"
            @change="reference(c, $event)"
          >
            <option value="">No link</option>
            <option v-for="v in links(c)" :key="v">{{ v }}</option>
          </select></label
        >
      </div>
    </details>
    <p v-for="issue in plan.issues" :key="issue" role="alert">{{ issue }}</p>
    <details>
      <summary>Compare a test schema and plan rollback</summary>
      <p>
        Uses {{ drivers[flowStudioState.dbDriver].resource }}. Confirm the driver is
        installed and running. Paste table definitions only. No connection is made.
      </p>
      <textarea
        v-model="snapshot"
        aria-label="Target schema"
        placeholder="Paste the result of SHOW CREATE TABLE for each table"
        maxlength="250000"
      />
      <p>
        {{
          snapshot
            ? 'Comparing a supplied snapshot. Review keys, defaults and driver compatibility manually.'
            : 'Showing a new installation. Back up existing records before changing a database.'
        }}
      </p>
      <p v-for="item in plan.notes" :key="item">{{ item }}</p>
      <h4>Proposed additions</h4>
      <pre>{{ plan.changes.join('\n') || 'No automatic changes proposed.' }}</pre>
      <h4>Rollback for these additions</h4>
      <p>
        Stop the resource first. Apply only after confirming each addition was new and its archive name is free.
        Keep an independent backup.
      </p>
      <pre>{{ plan.rollback.join('\n') || 'No rollback generated.' }}</pre>
    </details>
  </section>
</template>
<style scoped>
.schema {
  display: grid;
  gap: 9px;
  margin-top: 12px;
  font-size: 13px;
  line-height: 1.5;
  min-width: 0;
}
.schema details {
  border: 1px solid var(--line2);
  padding: 10px;
  border-radius: 5px;
}
.schema summary {
  cursor: pointer;
  font-weight: 600;
}
.schema p {
  color: var(--text2);
  margin: 6px 0;
  max-width: 84ch;
}
.schema p[role='alert'] {
  color: var(--warn);
}
.keys {
  display: grid;
  align-items: center;
  grid-template-columns: repeat(auto-fit, minmax(130px, 1fr));
  gap: 10px;
  margin-top: 7px;
}
.keys select,
.schema textarea {
  border: 1px solid var(--line2);
  background: var(--code);
  border-radius: 5px;
  color: var(--text);
  font: inherit;
  padding: 6px;
  width: 100%;
}
.schema textarea {
  min-height: 120px;
  font-family: var(--mono);
}
.schema pre {
  font: 12px/1.5 var(--mono);
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
</style>
