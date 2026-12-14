Config = {}
Config.ResourceName = 'river-bakery'
Config.Framework = 'standalone'
Config.DatabaseDriver = 'oxmysql'
Config.Debug = false

-- Map features synced from RDR3 World Map (1 items)
Config.Locations = {
    { type = 'location', label = 'River Bakery', sprite = 'blip_shop_store', coords = vector3(-324.72, 803.20, 117.88), heading = 0.0 },
}

-- Catalog, place and input shared by both sides.
ScoutActivity = {
    ['version'] = 1,
    ['id'] = '00000000-0000-4000-8000-000000000001',
    ['recipe'] = 'shop',
    ['title'] = 'River Bakery',
    ['locationId'] = '00000000-0000-4000-8000-000000000002',
    ['promptId'] = '00000000-0000-4000-8000-000000000003',
    ['callback'] = 'selectItem',
    ['products'] = {
        {
            ['id'] = '00000000-0000-4000-8000-000000000004',
            ['label'] = 'Bread',
            ['item'] = 'bread',
            ['price'] = 5,
            ['quantity'] = 1,
        },
        {
            ['id'] = '00000000-0000-4000-8000-000000000005',
            ['label'] = 'Coffee',
            ['item'] = 'coffee',
            ['price'] = 2,
            ['quantity'] = 1,
        },
        {
            ['id'] = '00000000-0000-4000-8000-000000000006',
            ['label'] = 'Apple pie',
            ['item'] = 'apple_pie',
            ['price'] = 8,
            ['quantity'] = 1,
        },
    },
    ['hours'] = {
        ['open'] = 0,
        ['close'] = 0,
    },
    ['role'] = '',
    ['receipt'] = 'local',
    ['startingCash'] = 50,
    ['shopId'] = '',
    ['minutes'] = 10,
    ['message'] = 'Welcome to Valentine. Enjoy your stay!',
    ['ingredient'] = 'flour',
    ['units'] = 2,
    ['framework'] = 'standalone',
    ['driver'] = 'oxmysql',
    ['resource'] = 'river-bakery',
    ['tableName'] = 'scout_river_bakery_0000000000_orders',
    ['location'] = {
        ['id'] = '00000000-0000-4000-8000-000000000002',
        ['label'] = 'River Bakery',
        ['x'] = -324.72,
        ['y'] = 803.2,
        ['z'] = 117.88,
        ['heading'] = 0,
        ['radius'] = 2.5,
    },
    ['input'] = {
        ['label'] = 'Browse goods',
        ['control'] = 1980406895,
        ['hold'] = true,
        ['ms'] = 850,
    },
    ['revision'] = '57412.277604979.963685381',
}
ScoutActivity.byId = {}
for _, product in ipairs(ScoutActivity.products) do ScoutActivity.byId[product.id] = product end
