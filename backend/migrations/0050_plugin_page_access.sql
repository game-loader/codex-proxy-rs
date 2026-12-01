-- 页面授权绑定当前制品，切换制品前必须先清除授权
alter table plugin_instances
    add constraint plugin_instances_id_artifact_sha256_uq unique (id, artifact_sha256);

create table plugin_page_access (
    instance_id uuid primary key,
    artifact_sha256 text not null,
    read_paths text[] not null,
    foreign key (instance_id, artifact_sha256)
        references plugin_instances (id, artifact_sha256) on delete cascade
);

create table plugin_page_access_groups (
    instance_id uuid not null references plugin_page_access (instance_id) on delete cascade,
    account_group_id text not null references account_groups (id) on delete cascade,
    primary key (instance_id, account_group_id)
);

create index plugin_page_access_groups_group_idx
    on plugin_page_access_groups (account_group_id, instance_id);
