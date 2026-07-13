INSERT INTO permissions (id, permission_key, description) VALUES
    ('018f2000-0000-7000-8000-000000000001', 'users.manage', 'Manage users and sessions'),
    ('018f2000-0000-7000-8000-000000000002', 'roles.manage', 'Manage roles and permissions'),
    ('018f2000-0000-7000-8000-000000000003', 'scripts.read', 'Read scripts and versions'),
    ('018f2000-0000-7000-8000-000000000004', 'scripts.write', 'Create and update scripts'),
    ('018f2000-0000-7000-8000-000000000005', 'schedules.read', 'Read schedules'),
    ('018f2000-0000-7000-8000-000000000006', 'schedules.write', 'Create and update schedules'),
    ('018f2000-0000-7000-8000-000000000007', 'runs.read', 'Read runs and logs'),
    ('018f2000-0000-7000-8000-000000000008', 'runs.start', 'Start and retry runs'),
    ('018f2000-0000-7000-8000-000000000009', 'runs.cancel', 'Cancel runs'),
    ('018f2000-0000-7000-8000-000000000010', 'env.read', 'Read environment variable metadata'),
    ('018f2000-0000-7000-8000-000000000011', 'env.write', 'Create and update non-secret variables'),
    ('018f2000-0000-7000-8000-000000000012', 'secrets.write', 'Create and replace encrypted values'),
    ('018f2000-0000-7000-8000-000000000013', 'sources.read', 'Read repository metadata'),
    ('018f2000-0000-7000-8000-000000000014', 'sources.write', 'Create and update repositories'),
    ('018f2000-0000-7000-8000-000000000015', 'sources.sync', 'Start repository synchronization'),
    ('018f2000-0000-7000-8000-000000000016', 'audit.read', 'Read audit events'),
    ('018f2000-0000-7000-8000-000000000017', 'settings.manage', 'Manage system settings'),
    ('018f2000-0000-7000-8000-000000000018', 'backups.manage', 'Create and download backups'),
    ('018f2000-0000-7000-8000-000000000019', 'imports.manage', 'Analyze and apply imports');

INSERT INTO roles (id, name, name_normalized, description, is_system, created_at_ms, updated_at_ms) VALUES
    ('018f2000-0000-7000-8000-000000000101', 'Admin', 'admin', 'Full system access', 1, 0, 0),
    ('018f2000-0000-7000-8000-000000000102', 'Maintainer', 'maintainer', 'Manage scripts and automation resources', 1, 0, 0),
    ('018f2000-0000-7000-8000-000000000103', 'Operator', 'operator', 'Start, cancel and inspect runs', 1, 0, 0),
    ('018f2000-0000-7000-8000-000000000104', 'Viewer', 'viewer', 'Read-only automation visibility', 1, 0, 0);

INSERT INTO role_permissions (role_id, permission_id, granted_at_ms)
SELECT '018f2000-0000-7000-8000-000000000101', id, 0 FROM permissions;

INSERT INTO role_permissions (role_id, permission_id, granted_at_ms)
SELECT '018f2000-0000-7000-8000-000000000102', id, 0
FROM permissions
WHERE permission_key IN (
    'scripts.read', 'scripts.write', 'schedules.read', 'schedules.write',
    'runs.read', 'runs.start', 'runs.cancel', 'env.read', 'env.write',
    'secrets.write', 'sources.read', 'sources.write', 'sources.sync', 'imports.manage'
);

INSERT INTO role_permissions (role_id, permission_id, granted_at_ms)
SELECT '018f2000-0000-7000-8000-000000000103', id, 0
FROM permissions
WHERE permission_key IN (
    'scripts.read', 'schedules.read', 'runs.read', 'runs.start', 'runs.cancel'
);

INSERT INTO role_permissions (role_id, permission_id, granted_at_ms)
SELECT '018f2000-0000-7000-8000-000000000104', id, 0
FROM permissions
WHERE permission_key IN ('scripts.read', 'schedules.read', 'runs.read');

INSERT INTO runtime_profiles (
    id, name, name_normalized, language, image_reference, image_digest,
    entrypoint_json, default_args_json, package_manager, is_active, is_system,
    created_at_ms, updated_at_ms
) VALUES
    (
        '018f2000-0000-7000-8000-000000000201', 'Shell system', 'shell system',
        'shell', 'bash:5.2', 'unresolved', '["bash"]', '[]', NULL, 0, 1, 0, 0
    ),
    (
        '018f2000-0000-7000-8000-000000000202', 'Python system', 'python system',
        'python', 'python:3.13-slim', 'unresolved', '["python"]', '[]', 'pip', 0, 1, 0, 0
    ),
    (
        '018f2000-0000-7000-8000-000000000203', 'JavaScript system', 'javascript system',
        'javascript', 'node:24-slim', 'unresolved', '["node"]', '[]', 'npm', 0, 1, 0, 0
    ),
    (
        '018f2000-0000-7000-8000-000000000204', 'TypeScript system', 'typescript system',
        'typescript', 'node:24-slim', 'unresolved', '["node"]', '[]', 'npm', 0, 1, 0, 0
    );
